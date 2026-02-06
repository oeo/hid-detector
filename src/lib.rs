//! Windows HID Device Detection Library
//!
//! This library provides a simple API for detecting and identifying HID devices
//! (keyboards, mice, gamepads) on Windows using the Raw Input API.
//!
//! # Example
//!
//! ```no_run
//! use hid_detector::{DeviceDetector, DetectionConfig};
//! use std::time::Duration;
//!
//! let config = DetectionConfig {
//!     keyboard_threshold: 2,
//!     mouse_threshold: 100,
//!     duration: Duration::from_secs(10),
//! };
//!
//! let detector = DeviceDetector::new(config).unwrap();
//! let devices = detector.detect().unwrap();
//!
//! for device in devices {
//!     println!("{}: {} ({})", device.name(), device.vid_pid(), device.device_type());
//! }
//! ```

use std::time::Duration;

#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::time::Instant;
#[cfg(windows)]
use windows::core::*;
#[cfg(windows)]
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
#[cfg(windows)]
use windows::Win32::Devices::HumanInterfaceDevice::*;
#[cfg(windows)]
use windows::Win32::Foundation::*;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::*;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::*;
#[cfg(windows)]
use windows::Win32::UI::Input::*;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;

/// Detected input device information
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    path: String,
    vid: Option<u16>,
    pid: Option<u16>,
    device_type: DeviceType,
    windows_name: Option<String>,
    inputs: u64,
}

#[cfg(test)]
impl Device {
    /// Create a device for testing purposes
    pub(crate) fn new_test(
        path: String,
        vid: Option<u16>,
        pid: Option<u16>,
        device_type: DeviceType,
        windows_name: Option<String>,
        inputs: u64,
    ) -> Self {
        Self {
            path,
            vid,
            pid,
            device_type,
            windows_name,
            inputs,
        }
    }
}

/// Type of input device
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceType {
    Mouse,
    Keyboard,
    Gamepad,
    Unknown,
}

impl Device {
    /// Get the display name of the device (Windows friendly name if available)
    pub fn name(&self) -> String {
        if let Some(ref name) = self.windows_name {
            if !name.is_empty() {
                return name.clone();
            }
        }
        if let (Some(v), Some(p)) = (self.vid, self.pid) {
            return format!("Device {:04X}:{:04X}", v, p);
        }
        "Unknown Device".to_string()
    }

    /// Get VID:PID as a formatted string
    pub fn vid_pid(&self) -> String {
        if let (Some(v), Some(p)) = (self.vid, self.pid) {
            format!("{:04X}:{:04X}", v, p)
        } else {
            "Unknown".to_string()
        }
    }

    /// Get the device path
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Get the device type
    pub fn device_type(&self) -> DeviceType {
        self.device_type
    }

    /// Get vendor ID
    pub fn vid(&self) -> Option<u16> {
        self.vid
    }

    /// Get product ID
    pub fn pid(&self) -> Option<u16> {
        self.pid
    }

    /// Get number of inputs received during detection
    pub fn input_count(&self) -> u64 {
        self.inputs
    }
}

impl std::fmt::Display for DeviceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeviceType::Mouse => write!(f, "Mouse"),
            DeviceType::Keyboard => write!(f, "Keyboard"),
            DeviceType::Gamepad => write!(f, "Gamepad"),
            DeviceType::Unknown => write!(f, "Unknown"),
        }
    }
}

/// Configuration for device detection
#[derive(Debug, Clone)]
pub struct DetectionConfig {
    /// Number of inputs required to confirm a keyboard (default: 2)
    pub keyboard_threshold: u64,
    /// Number of inputs required to confirm a mouse (default: 100)
    pub mouse_threshold: u64,
    /// How long to listen for input (default: 10 seconds)
    pub duration: Duration,
}

impl Default for DetectionConfig {
    fn default() -> Self {
        Self {
            keyboard_threshold: 2,
            mouse_threshold: 100,
            duration: Duration::from_secs(10),
        }
    }
}

/// Device detector
#[cfg(windows)]
pub struct DeviceDetector {
    config: DetectionConfig,
    hwnd: HWND,
}

#[cfg(not(windows))]
pub struct DeviceDetector {
    #[allow(dead_code)]
    config: DetectionConfig,
}

#[cfg(windows)]
impl DeviceDetector {
    /// Create a new device detector with the given configuration
    pub fn new(config: DetectionConfig) -> Result<Self> {
        let hwnd = create_window()?;
        register_devices(hwnd)?;
        Ok(Self { config, hwnd })
    }

    /// Run device detection and return confirmed devices
    pub fn detect(&self) -> Result<Vec<Device>> {
        self.detect_with_callback(|_| {})
    }

    /// Run device detection with a callback for each detected device
    pub fn detect_with_callback<F>(&self, mut on_device: F) -> Result<Vec<Device>>
    where
        F: FnMut(&Device),
    {
        let mut devices: HashMap<isize, DeviceInfo> = HashMap::new();
        let start = Instant::now();

        loop {
            if start.elapsed() > self.config.duration {
                break;
            }

            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_INPUT {
                        if let Some((handle, dev_type)) =
                            process_input(HRAWINPUT(msg.lParam.0 as _))
                        {
                            if let Some(dev) = devices.get_mut(&handle) {
                                dev.inputs += 1;

                                let threshold = if dev_type == 1 {
                                    self.config.keyboard_threshold
                                } else {
                                    self.config.mouse_threshold
                                };

                                if !dev.confirmed && dev.inputs >= threshold {
                                    dev.confirmed = true;
                                    let device = dev.to_device();
                                    on_device(&device);
                                }
                            } else {
                                if let Some(info) = get_device_info(HANDLE(handle as _), dev_type) {
                                    devices.insert(handle, info);
                                }
                            }
                        }
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(5));
        }

        Ok(devices
            .values()
            .filter(|d| d.confirmed)
            .map(|d| d.to_device())
            .collect())
    }
}

#[cfg(not(windows))]
impl DeviceDetector {
    /// Create a new device detector with the given configuration
    pub fn new(config: DetectionConfig) -> Result<Self, String> {
        Ok(Self { config })
    }

    /// Run device detection and return confirmed devices
    pub fn detect(&self) -> Result<Vec<Device>, String> {
        Err("Device detection is only supported on Windows".to_string())
    }

    /// Run device detection with a callback for each detected device
    pub fn detect_with_callback<F>(&self, _on_device: F) -> Result<Vec<Device>, String>
    where
        F: FnMut(&Device),
    {
        Err("Device detection is only supported on Windows".to_string())
    }
}

#[cfg(windows)]
impl Drop for DeviceDetector {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

// ============ Internal Types ============

#[cfg(windows)]
#[derive(Debug, Clone)]
struct DeviceInfo {
    path: String,
    vid: Option<u16>,
    pid: Option<u16>,
    dev_type: DeviceType,
    inputs: u64,
    windows_name: Option<String>,
    confirmed: bool,
}

#[cfg(windows)]
impl DeviceInfo {
    fn to_device(&self) -> Device {
        Device {
            path: self.path.clone(),
            vid: self.vid,
            pid: self.pid,
            device_type: self.dev_type,
            windows_name: self.windows_name.clone(),
            inputs: self.inputs,
        }
    }
}

// ============ Windows Device Name Lookup ============

#[cfg(windows)]
fn get_windows_device_name(device_path: &str) -> Option<String> {
    let path = device_path.to_uppercase();

    let device_id = if let Some(start) = path.find("HID#") {
        let rest = &path[start..];
        if let Some(guid_start) = rest.find("#{") {
            rest[..guid_start].replace('#', "\\")
        } else {
            return None;
        }
    } else {
        return None;
    };

    unsafe {
        let dev_info = SetupDiGetClassDevsW(
            Some(&GUID_DEVINTERFACE_HID),
            None,
            None,
            DIGCF_DEVICEINTERFACE | DIGCF_PRESENT,
        )
        .ok()?;

        let mut index = 0u32;
        loop {
            let mut dev_info_data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };

            if SetupDiEnumDeviceInfo(dev_info, index, &mut dev_info_data).is_err() {
                break;
            }
            index += 1;

            for property in [SPDRP_FRIENDLYNAME, SPDRP_DEVICEDESC] {
                let mut buffer = [0u16; 256];
                let mut required_size = 0u32;
                let mut reg_type = 0u32;

                if SetupDiGetDeviceRegistryPropertyW(
                    dev_info,
                    &dev_info_data,
                    property,
                    Some(&mut reg_type),
                    Some(std::slice::from_raw_parts_mut(
                        buffer.as_mut_ptr() as *mut u8,
                        buffer.len() * 2,
                    )),
                    Some(&mut required_size),
                )
                .is_ok()
                {
                    let null_pos = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                    let name = String::from_utf16_lossy(&buffer[..null_pos])
                        .trim()
                        .to_string();

                    if !name.is_empty() {
                        let mut instance_id = [0u16; 256];
                        if SetupDiGetDeviceInstanceIdW(
                            dev_info,
                            &dev_info_data,
                            Some(&mut instance_id),
                            None,
                        )
                        .is_ok()
                        {
                            let null_pos_inst = instance_id
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(instance_id.len());
                            let instance = String::from_utf16_lossy(&instance_id[..null_pos_inst])
                                .to_uppercase();

                            if device_id.contains(&instance)
                                || instance.contains(&device_id.replace("HID\\", ""))
                            {
                                let _ = SetupDiDestroyDeviceInfoList(dev_info);
                                return Some(name);
                            }
                        }
                    }
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(dev_info);
    }
    None
}

// ============ Window & Input Handling ============

#[cfg(windows)]
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("InputDetect");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            style: CS_HREDRAW | CS_VREDRAW,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hIcon: HICON::default(),
            hCursor: HCURSOR::default(),
            hbrBackground: HBRUSH::default(),
            lpszMenuName: PCWSTR::null(),
        };

        RegisterClassW(&wc);

        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            instance,
            None,
        )
    }
}

#[cfg(windows)]
fn register_devices(hwnd: HWND) -> Result<()> {
    let devices = [
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_MOUSE,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_KEYBOARD,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_GAMEPAD,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_JOYSTICK,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        },
    ];

    unsafe { RegisterRawInputDevices(&devices, std::mem::size_of::<RAWINPUTDEVICE>() as u32) }
}

#[cfg(windows)]
fn process_input(hraw: HRAWINPUT) -> Option<(isize, u32)> {
    unsafe {
        let mut size = 0u32;
        GetRawInputData(
            hraw,
            RID_INPUT,
            None,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );

        if size == 0 {
            return None;
        }

        let mut buf = vec![0u8; size as usize];
        let res = GetRawInputData(
            hraw,
            RID_INPUT,
            Some(buf.as_mut_ptr() as _),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );

        if res == u32::MAX {
            return None;
        }

        let raw = &*(buf.as_ptr() as *const RAWINPUT);
        let handle = raw.header.hDevice.0 as isize;
        let dev_type = raw.header.dwType;

        if dev_type == 0 {
            let mouse = &raw.data.mouse;
            let has_movement = mouse.lLastX != 0 || mouse.lLastY != 0;
            let has_button = mouse.Anonymous.Anonymous.usButtonFlags != 0;
            let has_wheel = mouse.Anonymous.Anonymous.usButtonData != 0;

            if has_movement || has_button || has_wheel {
                return Some((handle, dev_type));
            }
            return None;
        }

        Some((handle, dev_type))
    }
}

#[cfg(windows)]
fn get_device_info(handle: HANDLE, dev_type: u32) -> Option<DeviceInfo> {
    unsafe {
        let mut size = 0u32;
        GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, None, &mut size);

        let mut name_buf = vec![0u16; size as usize];
        let res = GetRawInputDeviceInfoW(
            handle,
            RIDI_DEVICENAME,
            Some(name_buf.as_mut_ptr() as _),
            &mut size,
        );

        if res == u32::MAX {
            return None;
        }

        let path = String::from_utf16_lossy(&name_buf)
            .trim_end_matches('\0')
            .to_string();

        let device_type = match dev_type {
            0 => DeviceType::Mouse,
            1 => DeviceType::Keyboard,
            2 => DeviceType::Gamepad,
            _ => DeviceType::Unknown,
        };

        let (vid, pid) = parse_vid_pid_from_path(&path);
        let windows_name = get_windows_device_name(&path);

        Some(DeviceInfo {
            path,
            vid,
            pid,
            dev_type: device_type,
            inputs: 1,
            windows_name,
            confirmed: false,
        })
    }
}

#[cfg(any(windows, test))]
fn parse_vid_pid_from_path(path: &str) -> (Option<u16>, Option<u16>) {
    let s = path.to_uppercase();

    let vid = s.find("VID_").and_then(|i| {
        let start = i + 4;
        let end = (start + 4).min(s.len());
        u16::from_str_radix(&s[start..end], 16).ok()
    });

    let pid = s.find("PID_").and_then(|i| {
        let start = i + 4;
        let end = (start + 4).min(s.len());
        u16::from_str_radix(&s[start..end], 16).ok()
    });

    (vid, pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ============ Device Tests ============

    #[test]
    fn test_device_name_with_windows_name() {
        let device = Device::new_test(
            "\\\\?\\HID#VID_1234&PID_5678".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Keyboard,
            Some("My Keyboard".to_string()),
            10,
        );

        assert_eq!(device.name(), "My Keyboard");
    }

    #[test]
    fn test_device_name_with_vid_pid() {
        let device = Device::new_test(
            "\\\\?\\HID#VID_1234&PID_5678".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            None,
            5,
        );

        assert_eq!(device.name(), "Device 1234:5678");
    }

    #[test]
    fn test_device_name_unknown() {
        let device = Device::new_test(
            "\\\\?\\HID#UNKNOWN".to_string(),
            None,
            None,
            DeviceType::Unknown,
            None,
            1,
        );

        assert_eq!(device.name(), "Unknown Device");
    }

    #[test]
    fn test_device_name_empty_windows_name() {
        let device = Device::new_test(
            "\\\\?\\HID#VID_ABCD&PID_EF01".to_string(),
            Some(0xABCD),
            Some(0xEF01),
            DeviceType::Gamepad,
            Some("".to_string()),
            20,
        );

        assert_eq!(device.name(), "Device ABCD:EF01");
    }

    #[test]
    fn test_device_vid_pid_formatted() {
        let device = Device::new_test(
            "path".to_string(),
            Some(0x046D),
            Some(0xC52B),
            DeviceType::Mouse,
            None,
            100,
        );

        assert_eq!(device.vid_pid(), "046D:C52B");
    }

    #[test]
    fn test_device_vid_pid_unknown() {
        let device = Device::new_test("path".to_string(), None, None, DeviceType::Unknown, None, 0);

        assert_eq!(device.vid_pid(), "Unknown");
    }

    #[test]
    fn test_device_getters() {
        let device = Device::new_test(
            "test_path".to_string(),
            Some(0x1111),
            Some(0x2222),
            DeviceType::Keyboard,
            Some("Test Device".to_string()),
            42,
        );

        assert_eq!(device.path(), "test_path");
        assert_eq!(device.device_type(), DeviceType::Keyboard);
        assert_eq!(device.vid(), Some(0x1111));
        assert_eq!(device.pid(), Some(0x2222));
        assert_eq!(device.input_count(), 42);
    }

    // ============ DeviceType Tests ============

    #[test]
    fn test_device_type_display() {
        assert_eq!(DeviceType::Mouse.to_string(), "Mouse");
        assert_eq!(DeviceType::Keyboard.to_string(), "Keyboard");
        assert_eq!(DeviceType::Gamepad.to_string(), "Gamepad");
        assert_eq!(DeviceType::Unknown.to_string(), "Unknown");
    }

    #[test]
    fn test_device_type_equality() {
        assert_eq!(DeviceType::Mouse, DeviceType::Mouse);
        assert_ne!(DeviceType::Mouse, DeviceType::Keyboard);
    }

    #[test]
    fn test_device_type_clone_copy() {
        let dt1 = DeviceType::Keyboard;
        let dt2 = dt1; // Should copy, not move
        assert_eq!(dt1, dt2);
    }

    // ============ DetectionConfig Tests ============

    #[test]
    fn test_detection_config_default() {
        let config = DetectionConfig::default();

        assert_eq!(config.keyboard_threshold, 2);
        assert_eq!(config.mouse_threshold, 100);
        assert_eq!(config.duration, Duration::from_secs(10));
    }

    #[test]
    fn test_detection_config_custom() {
        let config = DetectionConfig {
            keyboard_threshold: 5,
            mouse_threshold: 50,
            duration: Duration::from_secs(3),
        };

        assert_eq!(config.keyboard_threshold, 5);
        assert_eq!(config.mouse_threshold, 50);
        assert_eq!(config.duration, Duration::from_secs(3));
    }

    #[test]
    fn test_detection_config_clone() {
        let config1 = DetectionConfig::default();
        let config2 = config1.clone();

        assert_eq!(config1.keyboard_threshold, config2.keyboard_threshold);
        assert_eq!(config1.mouse_threshold, config2.mouse_threshold);
        assert_eq!(config1.duration, config2.duration);
    }

    // ============ VID/PID Parsing Tests ============

    #[test]
    fn test_parse_vid_pid_standard_format() {
        let path = "\\\\?\\HID#VID_046D&PID_C52B&MI_00#8&2f8a8e0d&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0x046D));
        assert_eq!(pid, Some(0xC52B));
    }

    #[test]
    fn test_parse_vid_pid_lowercase() {
        let path = "\\\\?\\hid#vid_1234&pid_5678";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0x1234));
        assert_eq!(pid, Some(0x5678));
    }

    #[test]
    fn test_parse_vid_pid_mixed_case() {
        let path = "HID#ViD_AbCd&PiD_eF01";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0xABCD));
        assert_eq!(pid, Some(0xEF01));
    }

    #[test]
    fn test_parse_vid_pid_only_vid() {
        let path = "\\\\?\\HID#VID_1234";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0x1234));
        assert_eq!(pid, None);
    }

    #[test]
    fn test_parse_vid_pid_only_pid() {
        let path = "\\\\?\\HID#PID_5678";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, None);
        assert_eq!(pid, Some(0x5678));
    }

    #[test]
    fn test_parse_vid_pid_neither() {
        let path = "\\\\?\\HID#UNKNOWN_DEVICE";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, None);
        assert_eq!(pid, None);
    }

    #[test]
    fn test_parse_vid_pid_invalid_hex() {
        let path = "\\\\?\\HID#VID_ZZZZ&PID_YYYY";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, None);
        assert_eq!(pid, None);
    }

    #[test]
    fn test_parse_vid_pid_short_values() {
        let path = "\\\\?\\HID#VID_0001&PID_0002";
        let (vid, pid) = parse_vid_pid_from_path(path);

        // Should parse 4 hex chars
        assert_eq!(vid, Some(0x0001));
        assert_eq!(pid, Some(0x0002));
    }

    #[test]
    fn test_parse_vid_pid_real_keyboard() {
        let path = "\\\\?\\HID#VID_31E3&PID_1322&MI_01#9&3973051c&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0x31E3));
        assert_eq!(pid, Some(0x1322));
    }

    #[test]
    fn test_parse_vid_pid_real_mouse() {
        let path = "\\\\?\\HID#VID_3710&PID_5402&MI_00#8&1ca5e627&0&0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}";
        let (vid, pid) = parse_vid_pid_from_path(path);

        assert_eq!(vid, Some(0x3710));
        assert_eq!(pid, Some(0x5402));
    }

    // ============ Device Equality Tests ============

    #[test]
    fn test_device_equality() {
        let device1 = Device::new_test(
            "path1".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            Some("Mouse".to_string()),
            10,
        );

        let device2 = Device::new_test(
            "path1".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            Some("Mouse".to_string()),
            10,
        );

        assert_eq!(device1, device2);
    }

    #[test]
    fn test_device_inequality_path() {
        let device1 = Device::new_test(
            "path1".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            None,
            10,
        );

        let device2 = Device::new_test(
            "path2".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            None,
            10,
        );

        assert_ne!(device1, device2);
    }

    #[test]
    fn test_device_inequality_vid_pid() {
        let device1 = Device::new_test(
            "path".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Keyboard,
            None,
            5,
        );

        let device2 = Device::new_test(
            "path".to_string(),
            Some(0x9999),
            Some(0x5678),
            DeviceType::Keyboard,
            None,
            5,
        );

        assert_ne!(device1, device2);
    }

    // ============ Edge Cases ============

    #[test]
    fn test_device_clone() {
        let device1 = Device::new_test(
            "test".to_string(),
            Some(0xFFFF),
            Some(0xFFFF),
            DeviceType::Gamepad,
            Some("Gamepad".to_string()),
            999,
        );

        let device2 = device1.clone();
        assert_eq!(device1, device2);
    }

    #[test]
    fn test_device_debug_format() {
        let device = Device::new_test(
            "test_path".to_string(),
            Some(0x1234),
            Some(0x5678),
            DeviceType::Mouse,
            None,
            42,
        );

        let debug_str = format!("{:?}", device);
        assert!(debug_str.contains("Device"));
        assert!(debug_str.contains("test_path"));
    }

    #[test]
    fn test_max_vid_pid_values() {
        let device = Device::new_test(
            "path".to_string(),
            Some(0xFFFF),
            Some(0xFFFF),
            DeviceType::Unknown,
            None,
            0,
        );

        assert_eq!(device.vid_pid(), "FFFF:FFFF");
    }

    #[test]
    fn test_zero_vid_pid_values() {
        let device = Device::new_test(
            "path".to_string(),
            Some(0x0000),
            Some(0x0000),
            DeviceType::Mouse,
            None,
            1,
        );

        assert_eq!(device.vid_pid(), "0000:0000");
    }

    #[test]
    fn test_detection_config_zero_thresholds() {
        let config = DetectionConfig {
            keyboard_threshold: 0,
            mouse_threshold: 0,
            duration: Duration::from_millis(0),
        };

        assert_eq!(config.keyboard_threshold, 0);
        assert_eq!(config.mouse_threshold, 0);
        assert_eq!(config.duration, Duration::from_millis(0));
    }

    #[test]
    fn test_detection_config_large_thresholds() {
        let config = DetectionConfig {
            keyboard_threshold: u64::MAX,
            mouse_threshold: u64::MAX,
            duration: Duration::from_secs(3600),
        };

        assert_eq!(config.keyboard_threshold, u64::MAX);
        assert_eq!(config.mouse_threshold, u64::MAX);
    }
}
