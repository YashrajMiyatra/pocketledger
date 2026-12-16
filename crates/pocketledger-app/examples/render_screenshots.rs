use pocketledger_app::build_ui;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
}

fn capture(window: &MinimalSoftwareWindow, out_path: &Path) {
    let width = 780u32;
    let height = 1640u32;
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
    window.set_size(PhysicalSize::new(width, height));
    window.request_redraw();
    slint::platform::update_timers_and_animations();

    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    let redrawn = window.draw_if_needed(|renderer| {
        renderer.render(buffer.make_mut_slice(), width as usize);
    });
    assert!(redrawn, "Expected software renderer to draw frame");

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut file = fs::File::create(out_path).unwrap();
    write!(file, "P6\n{width} {height}\n255\n").unwrap();
    file.write_all(buffer.as_bytes()).unwrap();
}

fn main() {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "docs/screenshots".to_string()),
    );
    let temp_data = std::env::temp_dir().join("pocketledger_screenshots_data");
    let _ = fs::remove_dir_all(&temp_data);

    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(HeadlessPlatform {
        window: window.clone(),
    }))
    .expect("Failed to set headless Slint platform");

    let ui = build_ui(temp_data.clone()).expect("Failed to build UI");
    ui.show().expect("Failed to show headless UI");
    ui.set_show_auth_page(false);
    ui.invoke_select_theme_mode(2); // Dark theme showcase

    // 1. Overview (Dark)
    ui.set_active_tab(0);
    capture(&window, &out_dir.join("01_overview.ppm"));

    // 2. Activity (Dark)
    ui.set_active_tab(1);
    capture(&window, &out_dir.join("02_activity.ppm"));

    // 3. Budgets (Dark)
    ui.set_active_tab(2);
    capture(&window, &out_dir.join("03_budgets.ppm"));

    // 4. Settings (Dark)
    ui.set_active_tab(3);
    capture(&window, &out_dir.join("04_settings.ppm"));

    // 5. Add/Edit Modal over Overview (Dark)
    ui.set_active_tab(0);
    ui.invoke_open_edit_modal(3);
    capture(&window, &out_dir.join("05_edit_modal.ppm"));

    // 6. Sign In / Sign Up screen (Dark)
    ui.set_show_auth_page(true);
    ui.set_auth_is_signup(true);
    capture(&window, &out_dir.join("06_auth.ppm"));

    // 7-8. Light theme showcase (Overview & Settings)
    ui.set_show_auth_page(false);
    ui.set_show_add_modal(false);
    ui.invoke_select_theme_mode(1);
    ui.set_active_tab(0);
    capture(&window, &out_dir.join("07_light_overview.ppm"));

    ui.set_active_tab(3);
    capture(&window, &out_dir.join("08_light_settings.ppm"));

    let _ = fs::remove_dir_all(&temp_data);
    println!("Rendered PPM frames to {}", out_dir.display());
}
