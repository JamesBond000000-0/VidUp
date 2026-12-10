//! One status/error information entry, mirroring .NET `StatusInformation`
//! (`VidUp.Business/StatusInformation.cs`): exactly the four
//! `[JsonProperty]` fields. JSON (de)serialization lives in the raw DTO
//! layer (Task 7); the domain type derives no serde.

use crate::domain::enums::StatusInformationType;
use chrono::NaiveDateTime;

/// A single timestamped status message with an error-kind flag set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusInformation {
    pub date_time: NaiveDateTime,
    pub code: String,
    pub message: String,
    pub status_information_type: StatusInformationType,
}

impl StatusInformation {
    /// C# `IsQuotaError`.
    pub fn is_quota_error(&self) -> bool {
        self.status_information_type
            .contains(StatusInformationType::QuotaError)
    }

    /// C# `IsAuthenticationError`.
    pub fn is_authentication_error(&self) -> bool {
        self.status_information_type
            .contains(StatusInformationType::AuthenticationError)
    }

    /// C# `IsAuthenticationApiResponseError`.
    pub fn is_authentication_api_response_error(&self) -> bool {
        self.status_information_type
            .contains(StatusInformationType::AuthenticationApiResponseError)
    }

    /// C# `IsOtherError`.
    pub fn is_other_error(&self) -> bool {
        self.status_information_type
            .contains(StatusInformationType::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::enums::StatusInformationType;
    use chrono::NaiveDate;

    fn sample() -> StatusInformation {
        StatusInformation {
            date_time: NaiveDate::from_ymd_opt(2021, 5, 6)
                .unwrap()
                .and_hms_opt(7, 8, 9)
                .unwrap(),
            code: "quotaExceeded".to_string(),
            message: "Quota exceeded".to_string(),
            status_information_type: StatusInformationType::QuotaError
                | StatusInformationType::Other,
        }
    }

    #[test]
    fn constructs_from_values() {
        let info = sample();
        assert_eq!(info.code, "quotaExceeded");
        assert_eq!(info.message, "Quota exceeded");
        assert_eq!(
            info.date_time,
            NaiveDate::from_ymd_opt(2021, 5, 6)
                .unwrap()
                .and_hms_opt(7, 8, 9)
                .unwrap()
        );
    }

    #[test]
    fn error_kind_helpers_match_csharp_properties() {
        let info = sample();
        assert!(info.is_quota_error());
        assert!(info.is_other_error());
        assert!(!info.is_authentication_error());
        assert!(!info.is_authentication_api_response_error());

        let auth = StatusInformation {
            status_information_type: StatusInformationType::AuthenticationError
                | StatusInformationType::AuthenticationApiResponseError,
            ..sample()
        };
        assert!(!auth.is_quota_error());
        assert!(!auth.is_other_error());
        assert!(auth.is_authentication_error());
        assert!(auth.is_authentication_api_response_error());
    }
}
