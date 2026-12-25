//! Preview viewport sizes transcribed from the reference `device-sizes` package.

#[derive(Clone, Copy, Debug)]
pub struct ViewportSize {
    pub id: &'static str,
    pub label: &'static str,
    pub width: f32,
    pub height: f32,
    pub fill: bool,
}

pub const ZOOM_LEVELS: &[(&str, f32)] = &[
    ("150%", 1.5),
    ("125%", 1.25),
    ("100%", 1.0),
    ("75%", 0.75),
    ("50%", 0.5),
];

pub const VIEWPORT_SIZES: &[ViewportSize] = &[
    ViewportSize { id: "normal", label: "Normal", width: 0.0, height: 0.0, fill: true },
    ViewportSize { id: "iphone15", label: "Apple iPhone 15 (6.1\")", width: 393.0, height: 852.0, fill: false },
    ViewportSize { id: "iphone15plus", label: "Apple iPhone 15 Plus (6.7\")", width: 430.0, height: 932.0, fill: false },
    ViewportSize { id: "iphone15pro", label: "Apple iPhone 15 Pro (6.1\")", width: 393.0, height: 852.0, fill: false },
    ViewportSize { id: "iphone15promax", label: "Apple iPhone 15 Pro Max (6.7\")", width: 430.0, height: 932.0, fill: false },
    ViewportSize { id: "iphone14", label: "Apple iPhone 14 (6.1\")", width: 390.0, height: 844.0, fill: false },
    ViewportSize { id: "iphone14plus", label: "Apple iPhone 14 Plus (6.7\")", width: 428.0, height: 926.0, fill: false },
    ViewportSize { id: "iphone14pro", label: "Apple iPhone 14 Pro (6.1\")", width: 393.0, height: 852.0, fill: false },
    ViewportSize { id: "iphone14promax", label: "Apple iPhone 14 Pro Max (6.7\")", width: 430.0, height: 932.0, fill: false },
    ViewportSize { id: "iphonese3", label: "Apple iPhone SE 3rd gen (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphone13", label: "Apple iPhone 13 (6.06\")", width: 390.0, height: 844.0, fill: false },
    ViewportSize { id: "iphone13mini", label: "Apple iPhone 13 mini (5.42\")", width: 360.0, height: 780.0, fill: false },
    ViewportSize { id: "iphone13pro", label: "Apple iPhone 13 Pro (6.06\")", width: 390.0, height: 844.0, fill: false },
    ViewportSize { id: "iphone13promax", label: "Apple iPhone 13 Pro Max (6.68\")", width: 428.0, height: 926.0, fill: false },
    ViewportSize { id: "iphone12", label: "Apple iPhone 12 (6.06\")", width: 390.0, height: 844.0, fill: false },
    ViewportSize { id: "iphone12mini", label: "Apple iPhone 12 mini (5.42\")", width: 360.0, height: 780.0, fill: false },
    ViewportSize { id: "iphone12pro", label: "Apple iPhone 12 Pro (6.06\")", width: 390.0, height: 844.0, fill: false },
    ViewportSize { id: "iphone12promax", label: "Apple iPhone 12 Pro Max (6.68\")", width: 428.0, height: 926.0, fill: false },
    ViewportSize { id: "iphonese2", label: "Apple iPhone SE 2nd gen (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphone11", label: "Apple iPhone 11 (6.1\")", width: 414.0, height: 896.0, fill: false },
    ViewportSize { id: "iphone11pro", label: "Apple iPhone 11 Pro (5.85\")", width: 375.0, height: 812.0, fill: false },
    ViewportSize { id: "iphone11promax", label: "Apple iPhone 11 Pro Max (6.46\")", width: 414.0, height: 896.0, fill: false },
    ViewportSize { id: "iphonexr", label: "Apple iPhone XR (6.06\")", width: 414.0, height: 896.0, fill: false },
    ViewportSize { id: "iphonexsmax", label: "Apple iPhone XS Max (6.46\")", width: 414.0, height: 896.0, fill: false },
    ViewportSize { id: "iphonexs", label: "Apple iPhone XS (5.85\")", width: 375.0, height: 812.0, fill: false },
    ViewportSize { id: "iphonex", label: "Apple iPhone X (5.85\")", width: 375.0, height: 812.0, fill: false },
    ViewportSize { id: "iphone8plus", label: "Apple iPhone 8 Plus (5.5\")", width: 360.0, height: 640.0, fill: false },
    ViewportSize { id: "iphone8", label: "Apple iPhone 8 (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphone7plus", label: "Apple iPhone 7 Plus (5.5\")", width: 360.0, height: 640.0, fill: false },
    ViewportSize { id: "iphone7", label: "Apple iPhone 7 (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphonese", label: "Apple iPhone SE 1st gen (4\")", width: 320.0, height: 568.0, fill: false },
    ViewportSize { id: "iphone6splus", label: "Apple iPhone 6S Plus (5.5\")", width: 360.0, height: 640.0, fill: false },
    ViewportSize { id: "iphone6s", label: "Apple iPhone 6s (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphone6plus", label: "Apple iPhone 6 Plus (5.5\")", width: 360.0, height: 640.0, fill: false },
    ViewportSize { id: "iphone6", label: "Apple iPhone 6 (4.7\")", width: 375.0, height: 667.0, fill: false },
    ViewportSize { id: "iphone5c", label: "Apple iPhone 5C (4\")", width: 320.0, height: 568.0, fill: false },
    ViewportSize { id: "iphone5s", label: "Apple iPhone 5S (4\")", width: 320.0, height: 568.0, fill: false },
    ViewportSize { id: "iphone5", label: "Apple iPhone 5 (4\")", width: 320.0, height: 568.0, fill: false },
    ViewportSize { id: "iphone4s", label: "Apple iPhone 4S (3.5\")", width: 320.0, height: 480.0, fill: false },
    ViewportSize { id: "iphone4", label: "Apple iPhone 4 (3.5\")", width: 320.0, height: 480.0, fill: false },
    ViewportSize { id: "iphone3gs", label: "Apple iPhone 3GS (3.5\")", width: 320.0, height: 480.0, fill: false },
    ViewportSize { id: "iphone3g", label: "Apple iPhone 3G (3.5\")", width: 320.0, height: 480.0, fill: false },
    ViewportSize { id: "iphone", label: "Apple iPhone (3.5\")", width: 320.0, height: 480.0, fill: false },
    ViewportSize { id: "ipadair5", label: "Apple iPad Air (5th gen) (10.9\")", width: 820.0, height: 1180.0, fill: false },
    ViewportSize { id: "ipadmini6", label: "Apple iPad Mini (6th gen) (8.3\")", width: 744.0, height: 1133.0, fill: false },
    ViewportSize { id: "ipad9", label: "Apple iPad 9th gen (10.2\")", width: 810.0, height: 1080.0, fill: false },
    ViewportSize { id: "ipadpro5_13", label: "Apple iPad Pro (5th gen 12.9\") (12.9\")", width: 1024.0, height: 1366.0, fill: false },
    ViewportSize { id: "ipadpro5_11", label: "Apple iPad Pro (5th gen 11\") (11\")", width: 834.0, height: 1194.0, fill: false },
    ViewportSize { id: "ipadair4", label: "Apple iPad Air (4th gen) (10.9\")", width: 820.0, height: 1180.0, fill: false },
    ViewportSize { id: "ipad8", label: "Apple iPad 8th gen (10.2\")", width: 810.0, height: 1080.0, fill: false },
    ViewportSize { id: "ipadpro4_13", label: "Apple iPad Pro (4th gen 12.9\") (12.9\")", width: 1024.0, height: 1366.0, fill: false },
    ViewportSize { id: "ipadpro4_11", label: "Apple iPad Pro (4th gen 11\") (11\")", width: 834.0, height: 1194.0, fill: false },
    ViewportSize { id: "ipad7", label: "Apple iPad 7th gen (10.2\")", width: 810.0, height: 1080.0, fill: false },
    ViewportSize { id: "ipadmini5", label: "Apple iPad Mini (5th gen) (7.9\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadair3", label: "Apple iPad Air (3rd gen) (10.5\")", width: 834.0, height: 1112.0, fill: false },
    ViewportSize { id: "ipadpro3_13", label: "Apple iPad Pro (3rd gen 12.9\") (12.9\")", width: 1024.0, height: 1366.0, fill: false },
    ViewportSize { id: "ipadpro3_11", label: "Apple iPad Pro (3rd gen 11\") (11\")", width: 834.0, height: 1194.0, fill: false },
    ViewportSize { id: "ipad6", label: "Apple iPad 6th gen (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadpro2_13", label: "Apple iPad Pro (2nd gen 12.9\") (12.9\")", width: 1024.0, height: 1366.0, fill: false },
    ViewportSize { id: "ipadpro2_11", label: "Apple iPad Pro (2nd gen 10.5\") (10.5\")", width: 834.0, height: 1112.0, fill: false },
    ViewportSize { id: "ipad5", label: "Apple iPad 5th gen (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadpro_10", label: "Apple iPad Pro (1st gen 9.7”) (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadpro_13", label: "Apple iPad Pro (1st gen 12.9\") (12.9\")", width: 1024.0, height: 1366.0, fill: false },
    ViewportSize { id: "ipadmini4", label: "Apple iPad mini 4 (7.9\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadair2", label: "Apple iPad Air 2 (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadmini3", label: "Apple iPad mini 3 (7.9\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadmini2", label: "Apple iPad mini 2 (7.9\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadair", label: "Apple iPad Air (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipad4", label: "Apple iPad 4th gen (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipadmini", label: "Apple iPad mini (7.9\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipad3", label: "Apple iPad 3rd gen (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipad2", label: "Apple iPad 2 (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "ipad", label: "Apple iPad (9.7\")", width: 768.0, height: 1024.0, fill: false },
    ViewportSize { id: "pixel7", label: "Google Google Pixel 7 (6.3\")", width: 360.0, height: 800.0, fill: false },
    ViewportSize { id: "galaxys22ultra", label: "Samsung Samsung Galaxy S22 Ultra 5G (6.8\")", width: 360.0, height: 772.0, fill: false },
    ViewportSize { id: "galaxya53", label: "Samsung Samsung Galaxy A53 5G (6.5\")", width: 360.0, height: 800.0, fill: false },
    ViewportSize { id: "redminote9pro", label: "Xiaomi Xiaomi Redmi Note 9 Pro (6.67\")", width: 360.0, height: 800.0, fill: false },
    ViewportSize { id: "12t", label: "Xiaomi Xiaomi 12T (6.67\")", width: 406.6667, height: 904.0, fill: false },
    ViewportSize { id: "12tpro", label: "Xiaomi Xiaomi 12T Pro (6.67\")", width: 406.6667, height: 904.0, fill: false },
    ViewportSize { id: "reno8pro", label: "Oppo Oppo Reno8 Pro (6.7\")", width: 360.0, height: 804.0, fill: false },
    ViewportSize { id: "p9litemini", label: "Huawei Huawei P9 lite mini (5\")", width: 360.0, height: 640.0, fill: false },
    ViewportSize { id: "x90proplus", label: "Vivo vivo X90 Pro+ (6.78\")", width: 360.0, height: 800.0, fill: false },
];

pub fn viewport_by_id(id: &str) -> Option<ViewportSize> {
    VIEWPORT_SIZES.iter().copied().find(|v| v.id == id)
}

pub fn zoom_scale(name: &str) -> f32 {
    ZOOM_LEVELS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap_or(1.0)
}

pub fn viewport_label(id: &str) -> &'static str {
    viewport_by_id(id).map(|v| v.label).unwrap_or("Normal")
}
