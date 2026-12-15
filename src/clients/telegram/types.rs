//! Minimal Bot API transport types. Unrecognized message fields rule out delegation.

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, IgnoredAny, MapAccess, Visitor},
};
use serde_json::Value;

#[derive(Deserialize)]
pub struct Chat {
    pub id: i64,
    pub title: Option<String>,
}

#[derive(Deserialize)]
pub struct User {
    pub id: u64,
    pub is_bot: bool,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub username: Option<String>,
}

#[derive(Deserialize)]
pub struct SentMessage {
    pub message_id: i64,
    pub date: i64,
    pub chat: Chat,
    pub document: Option<Attachment>,
}

/// Minimal target metadata for routing and service-loop suppression; never recurse.
#[derive(Deserialize)]
pub struct ReplyTarget {
    pub message_id: i64,
    pub from: Option<User>,
    pub text: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Attachment {
    pub file_id: String,
    pub file_unique_id: String,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

pub struct Message {
    pub message_id: i64,
    pub date: i64,
    pub chat: Chat,
    pub from: Option<User>,
    pub reply_to_message: Option<ReplyTarget>,
    pub text: Option<String>,
    pub caption: Option<String>,
    pub document: Option<Attachment>,
    pub photo: Vec<Attachment>,
    original_text_fields: bool,
}

impl Message {
    pub(crate) fn original_text_sender(&self) -> Option<u64> {
        const MAX_ID: u64 = (1 << 52) - 1;
        if !self.original_text_fields
            || self.message_id <= 0
            || !(1..=MAX_ID).contains(&self.chat.id.unsigned_abs())
            || self.text.as_ref().is_none_or(|text| text.trim().is_empty())
        {
            return None;
        }
        self.from
            .as_ref()
            .filter(|sender| !sender.is_bot && (1..=MAX_ID).contains(&sender.id))
            .map(|sender| sender.id)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "snake_case")]
enum MessageField {
    MessageId,
    Date,
    Chat,
    From,
    ReplyToMessage,
    Text,
    Entities,
    Caption,
    Document,
    Photo,
    MessageThreadId,
    IsTopicMessage,
    HasProtectedContent,
    LinkPreviewOptions,
    #[serde(other)]
    Other,
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MessageVisitor;
        impl<'de> Visitor<'de> for MessageVisitor {
            type Value = Message;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a Telegram message")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Message, A::Error> {
                use MessageField::*;
                let (mut message_id, mut date, mut chat, mut from, mut reply_to, mut text) =
                    (None, None, None, None, None, None);
                let (mut caption, mut document, mut photo) = (None, None, None);
                let mut original_text_fields = true;
                let mut has_entities = false;
                while let Some(field) = map.next_key()? {
                    match field {
                        MessageId => read_field(&mut map, &mut message_id, "message_id")?,
                        Date => read_field(&mut map, &mut date, "date")?,
                        Chat => read_field(&mut map, &mut chat, "chat")?,
                        From => read_field(&mut map, &mut from, "from")?,
                        ReplyToMessage => read_field(&mut map, &mut reply_to, "reply_to_message")?,
                        Text => read_field(&mut map, &mut text, "text")?,
                        Entities => {
                            let entities = map.next_value()?;
                            original_text_fields &= !has_entities && supported_entities(&entities);
                            has_entities = true;
                        }
                        Caption => {
                            original_text_fields = false;
                            read_field(&mut map, &mut caption, "caption")?;
                        }
                        Document => {
                            original_text_fields = false;
                            read_field(&mut map, &mut document, "document")?;
                        }
                        Photo => {
                            original_text_fields = false;
                            read_field(&mut map, &mut photo, "photo")?;
                        }
                        MessageThreadId | IsTopicMessage | HasProtectedContent
                        | LinkPreviewOptions => {
                            map.next_value::<IgnoredAny>()?;
                        }
                        Other => {
                            // Includes current and legacy forwarding, quotes, alternate senders,
                            // business and automated origins, and every other attachment kind.
                            original_text_fields = false;
                            map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let photo: Vec<Attachment> = photo.unwrap_or_default();
                if photo.len() > crate::config::INCOMING_ATTACHMENT_LIMIT {
                    return Err(de::Error::custom("photo metadata capacity"));
                }
                Ok(Message {
                    message_id: message_id.ok_or_else(|| de::Error::missing_field("message_id"))?,
                    date: date.ok_or_else(|| de::Error::missing_field("date"))?,
                    chat: chat.ok_or_else(|| de::Error::missing_field("chat"))?,
                    from: from.flatten(),
                    reply_to_message: reply_to.flatten(),
                    text: text.flatten(),
                    caption: caption.flatten(),
                    document: document.flatten(),
                    photo,
                    original_text_fields,
                })
            }
        }
        deserializer.deserialize_map(MessageVisitor)
    }
}

fn read_field<'de, A: MapAccess<'de>, T: Deserialize<'de>>(
    map: &mut A,
    field: &mut Option<T>,
    name: &'static str,
) -> Result<(), A::Error> {
    if field.is_some() {
        return Err(de::Error::duplicate_field(name));
    }
    *field = Some(map.next_value()?);
    Ok(())
}

fn supported_entities(value: &Value) -> bool {
    // Quotes and code lose their reference formatting when stored as plain text.
    value.as_array().is_some_and(|entities| {
        entities.iter().all(|entity| {
            matches!(
                entity["type"].as_str(),
                Some(
                    "mention"
                        | "hashtag"
                        | "cashtag"
                        | "bot_command"
                        | "url"
                        | "email"
                        | "phone_number"
                        | "bold"
                        | "italic"
                        | "underline"
                        | "strikethrough"
                        | "spoiler"
                        | "text_link"
                        | "text_mention"
                        | "custom_emoji"
                        | "date_time"
                )
            ) && entity["offset"].as_u64().is_some()
                && entity["length"].as_u64().is_some_and(|length| length > 0)
        })
    })
}

#[derive(Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
}

#[derive(Deserialize)]
pub struct WebhookInfo {
    pub url: String,
    pub pending_update_count: u64,
}

// Diagnostic output must not expose message bodies, file IDs, webhook URLs or identities.
macro_rules! redacted_debug {
    ($($name:ty),+ $(,)?) => {$(
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "([REDACTED])"))
            }
        }
    )+};
}
redacted_debug!(
    Chat,
    User,
    SentMessage,
    ReplyTarget,
    Attachment,
    Message,
    Update,
    WebhookInfo
);
