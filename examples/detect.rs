use hid_detector::{DetectionConfig, DeviceDetector};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Input Device Detector ===\n");
    println!("Press any key on your keyboard OR move your mouse to detect devices\n");

    let config = DetectionConfig {
        keyboard_threshold: 2,
        mouse_threshold: 100,
        duration: Duration::from_secs(10),
    };

    let detector = DeviceDetector::new(config)?;

    // Detect with callback for real-time feedback
    let devices = detector.detect_with_callback(|device| {
        println!("┌─────────────────────────────────────────────");
        println!("│ {} ({})", device.name(), device.device_type());
        println!("├─────────────────────────────────────────────");
        println!("│ VID:PID: {}", device.vid_pid());
        println!("│ Path:    {}", device.path());
        println!("└─────────────────────────────────────────────\n");
    })?;

    if devices.is_empty() {
        println!("\nNo devices detected. Try moving your mouse or pressing keys.");
    }

    Ok(())
}
