use crate::protocol::commands::{cmd_ping, cmd_shutdown, parse_esp_line, EspResponse};
use serialport::SerialPortType;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_LOG_LINES: usize = 200;

/// Metadata for an available Linux serial port.
#[derive(Debug, Clone)]
pub struct SerialPortInfo {
    pub port_name: String,
    pub label: String,
}

/// Lists available serial ports, prioritizing ttyACM and ttyUSB devices.
pub fn list_serial_ports() -> Vec<SerialPortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };

    let mut list: Vec<SerialPortInfo> = ports
        .into_iter()
        .filter(|p| {
            p.port_name.contains("ttyACM")
                || p.port_name.contains("ttyUSB")
                || matches!(p.port_type, SerialPortType::UsbPort(_))
        })
        .map(|p| {
            let label = match &p.port_type {
                SerialPortType::UsbPort(info) => {
                    let product = info.product.as_deref().unwrap_or("USB Serial");
                    format!("{} ({product})", p.port_name)
                }
                _ => p.port_name.clone(),
            };
            SerialPortInfo {
                port_name: p.port_name,
                label,
            }
        })
        .collect();

    list.sort_by(|a, b| a.port_name.cmp(&b.port_name));
    list
}

enum SerialWorkerMsg {
    SendLine(String),
    Disconnect,
}

/// Manages a persistent USB serial connection to the ESP32-S3 controller.
pub struct SerialClient {
    #[allow(dead_code)]
    port_name: String,
    tx: Sender<SerialWorkerMsg>,
    logs: Arc<Mutex<VecDeque<String>>>,
    connected: Arc<Mutex<bool>>,
    worker: Option<JoinHandle<()>>,
}

impl SerialClient {
    /// Opens a serial port and starts the background read + 2s heartbeat thread.
    pub fn connect<F>(port_name: &str, baud_rate: u32, on_response: F) -> Result<Self, String>
    where
        F: Fn(EspResponse) + Send + 'static,
    {
        let mut port = serialport::new(port_name, baud_rate)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|e| format!("Failed to open {port_name}: {e}"))?;

        // Keep DTR/RTS low so opening the port does not reset the ESP32-S3
        let _ = port.write_data_terminal_ready(false);
        let _ = port.write_request_to_send(false);

        let reader_port = port
            .try_clone()
            .map_err(|e| format!("Failed to clone serial handle: {e}"))?;

        let (tx, rx): (Sender<SerialWorkerMsg>, Receiver<SerialWorkerMsg>) = mpsc::channel();
        let logs = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES)));
        let connected = Arc::new(Mutex::new(true));

        let logs_writer = Arc::clone(&logs);
        let logs_reader = Arc::clone(&logs);
        let connected_flag = Arc::clone(&connected);

        let worker = thread::spawn(move || {
            // Spawn dedicated blocking line reader thread
            let connected_reader = Arc::clone(&connected_flag);
            let reader_handle = thread::spawn(move || {
                let mut reader = BufReader::new(reader_port);
                let mut line = String::new();
                while *connected_reader.lock().unwrap() {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            push_log(&logs_reader, format!("RX: {trimmed}"));
                            if let Some(resp) = parse_esp_line(trimmed) {
                                on_response(resp);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                        Err(e) => {
                            push_log(&logs_reader, format!("ERR: {e}"));
                            break;
                        }
                    }
                }
                *connected_reader.lock().unwrap() = false;
            });

            // Send initial ping immediately so ESP32 marks USB client connected
            let _ = write_json_line(&mut port, &cmd_ping());
            let mut last_ping = Instant::now();

            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(SerialWorkerMsg::SendLine(cmd)) => {
                        if let Err(e) = write_json_line(&mut port, &cmd) {
                            push_log(&logs_writer, format!("TX ERR: {e}"));
                            break;
                        }
                    }
                    Ok(SerialWorkerMsg::Disconnect) => {
                        let _ = write_json_line(&mut port, &cmd_shutdown());
                        let _ = port.flush();
                        thread::sleep(Duration::from_millis(50));
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if last_ping.elapsed() >= Duration::from_secs(2) {
                            if let Err(e) = write_json_line(&mut port, &cmd_ping()) {
                                push_log(&logs_writer, format!("PING ERR: {e}"));
                                break;
                            }
                            last_ping = Instant::now();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }

            *connected_flag.lock().unwrap() = false;
            let _ = reader_handle.join();
        });

        Ok(Self {
            port_name: port_name.to_string(),
            tx,
            logs,
            connected,
            worker: Some(worker),
        })
    }

    #[allow(dead_code)]
    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    pub fn is_connected(&self) -> bool {
        *self.connected.lock().unwrap()
    }

    pub fn send_command(&self, json_line: String) {
        let _ = self.tx.send(SerialWorkerMsg::SendLine(json_line));
    }

    pub fn recent_logs(&self) -> Vec<String> {
        self.logs.lock().unwrap().iter().cloned().collect()
    }

    pub fn disconnect(&mut self) {
        *self.connected.lock().unwrap() = false;
        let _ = self.tx.send(SerialWorkerMsg::Disconnect);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SerialClient {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn write_json_line(port: &mut Box<dyn serialport::SerialPort>, text: &str) -> std::io::Result<()> {
    let clean = text.trim_matches(|c| c == '\r' || c == '\n');
    port.write_all(clean.as_bytes())?;
    port.write_all(b"\n")?;
    Ok(())
}

fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, entry: String) {
    let mut guard = logs.lock().unwrap();
    if guard.len() >= MAX_LOG_LINES {
        guard.pop_front();
    }
    guard.push_back(entry);
}
