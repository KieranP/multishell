/// 64 by 32, green over red at the left and blue at the top right.
pub const HEIC: &[u8] = include_bytes!("sample_pictures/quarters.heic");
/// 32 by 64 once turned as its Exif says.
pub const JPEG_ON_ITS_SIDE: &[u8] = include_bytes!("sample_pictures/turned.jpg");
/// 16 by 16 of one colour, at 16 bits a channel.
pub const DISPLAY_P3: &[u8] = include_bytes!("sample_pictures/display-p3.png");
