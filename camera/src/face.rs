use crate::Image;
use ort::{session::Session, value::Tensor};
use std::io::{self, Error};
const SIZE: usize = 640;

pub struct Detector(Session);
#[derive(Debug, Clone, Copy)]
pub struct Face {
    pub confidence: f32,
    pub points: [[f32; 2]; 5],
}
impl Detector {
    pub fn new() -> io::Result<Self> {
        let path = std::env::var("ORT_DYLIB_PATH").unwrap_or_else(|_| "libonnxruntime.so.1".into());
        ort::init_from(path).map_err(Error::other)?.commit();
        let session = Session::builder()
            .map_err(Error::other)?
            .with_intra_threads(2)
            .map_err(|e| Error::other(e.to_string()))?
            .commit_from_memory(include_bytes!("../models/yunet.onnx"))
            .map_err(Error::other)?;
        Ok(Self(session))
    }
    pub fn detect(&mut self, frame: &Image) -> io::Result<Option<Face>> {
        let mut pixels = vec![0f32; SIZE * SIZE * 3];
        let x0 = (SIZE - frame.width.min(SIZE)) / 2;
        let y0 = (SIZE - frame.height.min(SIZE)) / 2;
        for (y, row) in frame
            .pixels
            .chunks_exact(frame.stride)
            .take(frame.height.min(SIZE))
            .enumerate()
        {
            let begin = (y + y0) * SIZE + x0;
            for (dest, &v) in pixels[begin..]
                .iter_mut()
                .zip(&row[..frame.width.min(SIZE)])
            {
                *dest = v.into();
            }
        }
        pixels.copy_within(0..SIZE * SIZE, SIZE * SIZE);
        pixels.copy_within(0..SIZE * SIZE, 2 * SIZE * SIZE);
        let tensor = Tensor::from_array(([1, 3, SIZE, SIZE], pixels)).map_err(Error::other)?;
        let results = self.0.run(ort::inputs![tensor]).map_err(Error::other)?;
        let mut best = None;
        let mut confidence = 0.4;
        for stride in [8, 16, 32] {
            let get = |prefix: &str| -> io::Result<&[f32]> {
                Ok(results
                    .get(format!("{prefix}_{stride}"))
                    .ok_or_else(|| Error::other("Missing YuNet output"))?
                    .try_extract_tensor::<f32>()
                    .map_err(Error::other)?
                    .1)
            };
            let cls = get("cls")?;
            let obj = get("obj")?;
            let kps = get("kps")?;
            for (index, (&c, &o)) in cls.iter().zip(obj).enumerate() {
                let score = (c * o.clamp(0., 1.)).sqrt();
                if !score.is_finite() || score <= confidence {
                    continue;
                }
                let Some(coords) = kps.get(index * 10..index * 10 + 10) else {
                    continue;
                };
                let x = index % (SIZE / stride);
                let y = index / (SIZE / stride);
                let points = std::array::from_fn(|i| {
                    [
                        (x as f32 + coords[i * 2]) * stride as f32 - x0 as f32,
                        (y as f32 + coords[i * 2 + 1]) * stride as f32 - y0 as f32,
                    ]
                });
                confidence = score;
                best = Some(Face { confidence, points });
            }
        }
        Ok(best)
    }
}
