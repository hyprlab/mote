//! RDSTLS ([MS-RDPBCGR] 5.4.5.3), the security GNOME Remote Login hands a
//! session over with: the Server Redirection PDU carries a password the
//! client can't read, encrypted for the target, and the client passes it on
//! inside TLS with the redirection's GUID. IronRDP's connector does the
//! exchange; this says when to ask it to.

use ironrdp_pdu::rdp::server_redirection::{ServerRedirectionFlags, ServerRedirectionPdu};

/// Whether following `pdu` takes RDSTLS: its password is encrypted for the
/// target.
pub(super) fn needed(pdu: &ServerRedirectionPdu) -> bool {
    pdu.password.is_some()
        && pdu
            .flags
            .contains(ServerRedirectionFlags::PASSWORD_IS_PK_ENCRYPTED)
}

/// The routing token to send back, without the line end the X.224 request
/// adds again.
pub(super) fn routing_token(pdu: &ServerRedirectionPdu) -> Option<String> {
    let info = pdu.load_balance_info.as_ref()?;
    Some(
        String::from_utf8_lossy(info)
            .trim_end_matches("\r\n")
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_rdstls_only_for_an_encrypted_password() {
        let mut pdu = ServerRedirectionPdu {
            password: Some(vec![1]),
            ..Default::default()
        };
        assert!(!needed(&pdu));
        pdu.flags = ServerRedirectionFlags::PASSWORD_IS_PK_ENCRYPTED;
        assert!(needed(&pdu));
    }
}
