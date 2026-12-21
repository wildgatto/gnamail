export interface AccountRecord {
  id: number;
  email: string;
  provider: string;
  display_name: string;
  imap_host: string;
  imap_port: number;
  smtp_host: string;
  smtp_port: number;
  caldav_url: string;
  signature: string;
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
  thread_id?: string | null;
  subject: string;
  from_addr: string;
  date_utc: string;
  snippet: string;
  is_read: boolean;
  is_flagged: boolean;
  has_attachments: boolean;
}

export interface DraftRecord {
  id: number;
  account_id: number;
  to_addr: string;
  cc_addr: string;
  bcc_addr: string;
  subject: string;
  body_text: string;
  body_html: string | null;
  updated_at: string;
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
  blocked_trackers?: number;
  list_unsubscribe?: string | null;
  attachments: AttachmentRecord[];
}

export interface MailRuleRecord {
  id: number;
  name: string;
  field: string;
  pattern: string;
  action: string;
  target_folder_id: number | null;
  enabled: boolean;
}

export interface ScheduledSendRecord {
  id: number;
  account_id: number;
  payload_json: string;
  send_at_utc: string;
  status: string;
}

export interface CalendarEventRecord {
  id: number;
  account_id: number;
  uid: string;
  calendar_id: string;
  summary: string;
  description: string;
  location: string;
  start_utc: string;
  end_utc: string;
  all_day: boolean;
  rrule: string | null;
  etag: string | null;
}

export interface ContactRecord {
  id: number;
  account_id: number | null;
  email: string;
  display_name: string;
  phone: string;
  organization: string;
  source: string;
  created_at: string;
}
