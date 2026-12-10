pub mod error;

pub use error::{
    HttpStatusError, YoutubeError, create_generic_status_information,
    create_http_status_information,
};
