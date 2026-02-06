// Simple example showing library usage in another project

use hid_detector::{DetectionConfig, DeviceDetector};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Use default config
    let detector = DeviceDetector::new(DetectionConfig::default())?;

    println!("Detecting devices for 10 seconds...\n");

    let devices = detector.detect()?;

    println!("Found {} device(s):\n", devices.len());

    for device in devices {
        println!("Device: {}", device.name());
        println!("  Type: {}", device.device_type());
        println!("  VID:PID: {}", device.vid_pid());
        println!("  Inputs: {}", device.input_count());
        println!();
    }

    Ok(())
}
