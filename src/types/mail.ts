export interface FolderInfo {
  name: string;
  role: string;
  unread_count: number;
}

export interface EnvelopeSummary {
  uid: number;
  subject: string;
  from_addr: string;
  date_utc: string;
  is_read: boolean;
}
