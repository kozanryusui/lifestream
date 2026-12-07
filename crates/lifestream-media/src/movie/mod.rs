//! Movie stream decoding and the planar YUV movie material.
//!
//! Scene movie runtimes open a [`MovieDecoder`] on the movie bytes, upload
//! decoded frames into [`MovieMaterial`] textures, and place the quad. Camera
//! packets, completion and composition with scene geometry stay with the scene.

mod decoder;
mod material;

pub use decoder::{
    MovieDecoder, MovieStreamMetadata, MovieVideoFrame, MovieVideoStream, MovieYuv420Dimensions,
    MovieYuv420Planes,
};
pub use material::{MovieMaterial, MovieMaterialPlugin};
