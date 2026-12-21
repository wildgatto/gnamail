export interface AccountRecord {
  id: number;
  email: string;
  provider: string;
  display_name: string;
  imap_host: string;
  imap_port: number;
  smtp_host: string;
  smtp_port: number;
}

export interface FolderInfo {
  name: string;
  role: string;
  unread_count: number;
}

export interface FolderRecord {
  id: number;
  account_id: number;
  account_email: string;
  account_provider: string;
  name: string;
  role: string;
  uidvalidity: number | null;
  unread_count: number;
  total_count: number;
}

export interface EnvelopeSummary {
  uid: number;
  message_id: string | null;
  subject: string;
  from_addr: string;
  to_addr: string;
  date_utc: string;
  is_read: boolean;
}

export interface CachedMessage {
  id: number;
  account_id: number;
  folder_id: number;
  uid: number;
  subject: string;
  from_addr: string;
  date_utc: string;
  snippet: string;
  is_read: boolean;
  is_flagged: boolean;
  has_attachments: boolean;
}

export interface SearchResult {
  id: number;
  folder_id: number;
  uid: number;
  subject: string;
  from_addr: string;
  date_utc: string;
  snippet: string;
  is_read: boolean;
  rank: number;
}

export interface AttachmentRecord {
  id: number;
  message_id: number;
  filename: string;
  mime_type: string;
  size_bytes: number;
  content_id: string | null;
}

export interface MessageBodyResponse {
  id: number;
  subject: string;
  from_addr: string;
  to_addr: string;
  date_utc: string;
  sanitized_html: string | null;
  body_text: string;
  blocked_remote_images: boolean;
  attachments: AttachmentRecord[];
}
