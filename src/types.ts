export interface DownloadOptions {
  format: string;
  mp3: boolean;
  subtitles: boolean;
  subDir: string;
}

export type TaskState = "queued" | "running" | "done" | "failed" | "cancelled";

export interface Task {
  id: number;
  url: string;
  title: string;
  outDir: string;
  options: DownloadOptions;
  state: TaskState;
  message?: string;
  percent: number;
  speed: string;
  eta: string;
  stage: string;
  downloadedBytes: number;
  totalBytes: number | null;
}

export type CookieSource =
  | { type: "none" }
  | { type: "browser"; name: string }
  | { type: "file"; path: string };

export interface Settings {
  downloadDir: string;
  concurrency: number;
  defaultQuality: string;
  cookieSource: CookieSource;
  subtitleLangs: string;
  ytdlpPath: string | null;
  ffmpegPath: string | null;
  /** null = 跟随系统代理；"" = 强制直连；其他 = 指定代理地址 */
  proxy: string | null;
}

export interface FormatInfo {
  formatId: string;
  ext: string;
  height: number | null;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  filesize: number | null;
  filesizeApprox: number | null;
  formatNote: string | null;
}

export interface VideoInfo {
  id: string;
  title: string;
  uploader: string | null;
  duration: number | null;
  thumbnail: string | null;
  webpageUrl: string;
  formats: FormatInfo[];
}

export interface PlaylistEntry {
  id: string;
  title: string | null;
  duration: number | null;
  url: string;
}

export interface PlaylistInfo {
  id: string;
  title: string | null;
  entries: PlaylistEntry[];
  webpageUrl: string;
}

export type ExtractResult = ({ kind: "video" } & VideoInfo) | ({ kind: "playlist" } & PlaylistInfo);

export interface EnvStatus {
  ytdlpFound: boolean;
  ytdlpVersion: string;
  ytdlpPath: string | null;
  ffmpegFound: boolean;
  ffmpegPath: string | null;
}

export interface EnqueueItem {
  url: string;
  title: string;
  options: DownloadOptions;
}
