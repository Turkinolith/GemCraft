//! Bounded offline raster encoders. GIF uses a deterministic RGB332 palette.
use crate::{
    geometry::Solid,
    optical_gpu::{self, OpticalCamera, Tracer},
    optics::OpticalSettings,
};
use eframe::wgpu;
use image::ImageEncoder;
use std::{
    io::Cursor,
    sync::{atomic::AtomicBool, mpsc},
    time::Duration,
};
pub const MAX_OUTPUT: usize = 128 * 1024 * 1024;
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Frame {
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || u64::from(self.width) * u64::from(self.height) > 8_000_000
            || self.rgba.len() != self.width as usize * self.height as usize * 4
        {
            return Err("Image dimensions/pixels are invalid or exceed 8 megapixels.".into());
        }
        Ok(())
    }
    pub fn png(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let mut out = vec![];
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(
                &self.rgba,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
        Ok(out)
    }
}
pub fn render(
    tracer: &Tracer,
    solid: &Solid,
    camera: OpticalCamera,
    settings: &OpticalSettings,
    size: [u32; 2],
    samples: u32,
    cancel: &AtomicBool,
) -> Result<Frame, String> {
    if size.contains(&0)
        || u64::from(size[0]) * u64::from(size[1]) > 8_000_000
        || !(1..=256).contains(&samples)
    {
        return Err("Use 1-256 samples and at most 8 megapixels.".into());
    }
    let (planes, params) = optical_gpu::scene_bytes(solid, camera, settings, size)?;
    tracer.set_environment(settings);
    tracer.set_geometry(solid, camera.extent);
    let target = tracer.target(size);
    tracer.render_blocking(&target, &planes, &params, 0, samples, cancel)?;
    read_texture(&tracer.device, &tracer.queue, &target.texture, size)
}
pub fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    size: [u32; 2],
) -> Result<Frame, String> {
    let row = (size[0] * 4).div_ceil(256) * 256;
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Output image readback"),
        size: u64::from(row) * u64::from(size[1]),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &read,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(size[1]),
            },
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(30))
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let data = read
        .slice(..)
        .get_mapped_range()
        .map_err(|e| e.to_string())?;
    let rgba = data
        .chunks(row as usize)
        .flat_map(|r| r[..size[0] as usize * 4].iter().copied())
        .collect();
    drop(data);
    read.unmap();
    Ok(Frame {
        width: size[0],
        height: size[1],
        rgba,
    })
}
pub struct Gif {
    bytes: Vec<u8>,
    size: [u32; 2],
    frames: u32,
    fps: u32,
}
impl Gif {
    pub fn new(size: [u32; 2], fps: u32) -> Result<Self, String> {
        if size.contains(&0) || size[0] > 2048 || size[1] > 2048 || !(1..=50).contains(&fps) {
            return Err("GIF supports up to 2048 pixels per side and 1-50 FPS.".into());
        }
        let mut bytes = b"GIF89a".to_vec();
        bytes.extend((size[0] as u16).to_le_bytes());
        bytes.extend((size[1] as u16).to_le_bytes());
        bytes.extend([0xf7, 0, 0]);
        for i in 0..256u32 {
            bytes.extend([
                (((i >> 5) & 7) * 255 / 7) as u8,
                (((i >> 2) & 7) * 255 / 7) as u8,
                ((i & 3) * 255 / 3) as u8,
            ]);
        }
        bytes.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
        Ok(Self {
            bytes,
            size,
            frames: 0,
            fps,
        })
    }
    pub fn push(&mut self, frame: &Frame) -> Result<(), String> {
        frame.validate()?;
        if [frame.width, frame.height] != self.size || self.frames >= 240 {
            return Err("GIF frame size changed or 240-frame limit exceeded.".into());
        }
        let ticks = |n: u32| (n * 100 + self.fps / 2) / self.fps;
        let delay = (ticks(self.frames + 1) - ticks(self.frames)).max(2) as u16;
        self.bytes.extend([0x21, 0xf9, 4, 4]);
        self.bytes.extend(delay.to_le_bytes());
        self.bytes.extend([0, 0, 0x2c, 0, 0, 0, 0]);
        self.bytes.extend((self.size[0] as u16).to_le_bytes());
        self.bytes.extend((self.size[1] as u16).to_le_bytes());
        self.bytes.extend([0, 8]);
        // Clear before 9-bit dictionary growth: portable, bounded literal LZW.
        let mut packed = vec![];
        let (mut bits, mut count) = (0u32, 0u32);
        let mut code = |value: u32| {
            bits |= value << count;
            count += 9;
            while count >= 8 {
                packed.push(bits as u8);
                bits >>= 8;
                count -= 8;
            }
        };
        for chunk in frame.rgba.chunks(1000) {
            code(256);
            for pixel in chunk.as_chunks::<4>().0.iter() {
                let r = (u32::from(pixel[0]) * 7 + 127) / 255;
                let g = (u32::from(pixel[1]) * 7 + 127) / 255;
                let b = (u32::from(pixel[2]) * 3 + 127) / 255;
                code((r << 5) | (g << 2) | b);
            }
        }
        code(257);
        if count > 0 {
            packed.push(bits as u8);
        }
        for chunk in packed.chunks(255) {
            self.bytes.push(chunk.len() as u8);
            self.bytes.extend(chunk);
        }
        self.bytes.push(0);
        self.frames += 1;
        if self.bytes.len() > MAX_OUTPUT {
            return Err("GIF exceeds 128 MiB; reduce dimensions or duration.".into());
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        if self.frames < 2 {
            return Err("An animation needs at least two frames.".into());
        }
        self.bytes.push(0x3b);
        Ok(self.bytes)
    }
}
pub fn decode_png(bytes: &[u8]) -> Result<Frame, String> {
    if bytes.len() > 32 * 1024 * 1024 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Expected a PNG of at most 32 MiB.".into());
    }
    let reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 8_000_000 {
        return Err("PNG exceeds 8 megapixels.".into());
    }
    let im = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    Ok(Frame {
        width: w,
        height: h,
        rgba: im.into_raw(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_round_trip_and_gif_timing() {
        let f = Frame {
            width: 3,
            height: 2,
            rgba: [255, 20, 10, 255].repeat(6),
        };
        let p = f.png().unwrap();
        assert_eq!(decode_png(&p).unwrap().rgba, f.rgba);
        let mut g = Gif::new([3, 2], 24).unwrap();
        for _ in 0..24 {
            g.push(&f).unwrap();
        }
        let bytes = g.finish().unwrap();
        assert!(bytes.starts_with(b"GIF89a") && bytes.ends_with(&[0x3b]));
        assert!(Gif::new([5000, 1], 24).is_err());
        assert!(decode_png(b"bad").is_err());
    }
}
