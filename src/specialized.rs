use {
    crate::error::{DownloadError, Result},
    reqwest::{Client, header},
    serde::Deserialize,
    std::path::Path,
    tokio::{fs::File, io::AsyncWriteExt},
};

#[allow(async_fn_in_trait)]
pub trait SiteDownloader: Send + Sync {
    async fn get_download_url(&self, input: &str) -> Result<DownloadInfo>;
    fn site_id(&self) -> &str;
}

#[derive(Debug, Clone)]
pub struct DownloadInfo {
    pub url: String,
    pub filename: Option<String>,
    pub description: Option<String>,
    pub auth_token: Option<String>,
}

impl DownloadInfo {
    pub async fn download_simple(&self, output_path: &Path) -> Result<()> {
        let client = Client::builder()
            .user_agent("Mozilla/5.0 (compatible; RPDL/1.0)")
            .build()?;

        let mut request = client.get(&self.url);

        if let Some(ref token) = self.auth_token {
            request = request.bearer_auth(token);
        }

        let response = request.send().await?.error_for_status()?;
        let bytes = response.bytes().await?;

        let mut file = File::create(output_path).await?;
        file.write_all(&bytes).await?;
        file.flush().await?;
        file.sync_all().await?;

        Ok(())
    }

    pub async fn supports_chunking(&self) -> bool {
        let Ok(client) = Client::builder()
            .user_agent("Mozilla/5.0 (compatible; RPDL/1.0)")
            .build()
        else {
            return false;
        };

        let Ok(response) = client.head(&self.url).send().await else {
            return false;
        };

        let has_content_length = response.headers().get("content-length").is_some();
        let accepts_ranges = response
            .headers()
            .get("accept-ranges")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);

        has_content_length && accepts_ranges
    }
}

pub struct SpecializedDownloaderManager {
    github_token: Option<String>,
}

impl SpecializedDownloaderManager {
    pub fn new() -> Self {
        Self { github_token: None }
    }

    pub fn with_github_token(mut self, token: String) -> Self {
        self.github_token = Some(token);
        self
    }

    pub async fn download_github(
        &self,
        repo: &str,
        tag: Option<&str>,
        asset: Option<&str>,
    ) -> Result<DownloadInfo> {
        let downloader = GitHubDownloader::new(self.github_token.clone())?;
        downloader.get_download_url_v2(repo, tag, asset).await
    }
}

impl Default for SpecializedDownloaderManager {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

pub struct GitHubDownloader {
    client: Client,
    token: Option<String>,
}

impl GitHubDownloader {
    pub fn new(token: Option<String>) -> Result<Self> {
        let mut headers = header::HeaderMap::new();
        headers.insert(
            header::ACCEPT,
            header::HeaderValue::from_static("application/vnd.github+json"),
        );

        let client = Client::builder()
            .user_agent("rpdl/0.1.0")
            .default_headers(headers)
            .build()
            .map_err(|e| {
                DownloadError::InvalidUrl(format!("Failed to initialize GitHub client: {}", e))
            })?;

        Ok(Self { client, token })
    }

    async fn fetch_release(&self, api_url: &str) -> Result<GitHubRelease> {
        let mut req = self.client.get(api_url);
        if let Some(ref token) = self.token {
            req = req.bearer_auth(token);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| DownloadError::InvalidUrl(format!("GitHub API request failed: {}", e)))?
            .error_for_status()
            .map_err(|e| DownloadError::InvalidUrl(format!("GitHub API error: {}", e)))?;

        resp.json::<GitHubRelease>().await.map_err(|e| {
            DownloadError::InvalidUrl(format!("Failed to parse GitHub response: {}", e))
        })
    }

    pub async fn get_download_url_v2(
        &self,
        repo: &str,
        tag: Option<&str>,
        asset: Option<&str>,
    ) -> Result<DownloadInfo> {
        let (repo_path, commit) = if let Some(idx) = repo.find('#') {
            (&repo[..idx], Some(&repo[idx + 1..]))
        } else {
            (repo, None)
        };

        let parts: Vec<&str> = repo_path.split('/').collect();
        if parts.len() != 2 {
            return Err(DownloadError::InvalidUrl(
                "Format must be 'owner/repo' or 'owner/repo#commit'".into(),
            ));
        }

        let owner = parts[0];
        let repo_name = parts[1];

        if let Some(commit_hash) = commit {
            let url = format!(
                "https://github.com/{}/{}/archive/{}.zip",
                owner, repo_name, commit_hash
            );
            let filename = format!("{}-{}.zip", repo_name, commit_hash);
            let description = format!("{}/{} @ {}", owner, repo_name, commit_hash);

            return Ok(DownloadInfo {
                url,
                filename: Some(filename),
                description: Some(description),
                auth_token: self.token.clone(),
            });
        }

        let Some(tag_name) = tag else {
            let url = format!(
                "https://github.com/{}/{}/archive/refs/heads/main.zip",
                owner, repo_name
            );
            let filename = format!("{}-main.zip", repo_name);
            let description = format!("{}/{} - main branch source", owner, repo_name);

            return Ok(DownloadInfo {
                url,
                filename: Some(filename),
                description: Some(description),
                auth_token: self.token.clone(),
            });
        };

        let api_url = format!(
            "https://api.github.com/repos/{}/{}/releases/tags/{}",
            owner, repo_name, tag_name
        );
        let release = self.fetch_release(&api_url).await?;

        if let Some(asset_name) = asset {
            let found_asset = release
                .assets
                .iter()
                .find(|a| a.name.contains(asset_name))
                .ok_or_else(|| {
                    DownloadError::InvalidUrl(format!("No asset matching '{}' found", asset_name))
                })?;

            return Ok(DownloadInfo {
                url: found_asset.browser_download_url.clone(),
                filename: Some(found_asset.name.clone()),
                description: Some(format!(
                    "{}/{} - Release {} - {}",
                    owner, repo_name, release.tag_name, found_asset.name
                )),
                auth_token: self.token.clone(),
            });
        }

        let first_asset = release.assets.first().ok_or_else(|| {
            DownloadError::InvalidUrl(format!("No assets found in release '{}'", tag_name))
        })?;

        Ok(DownloadInfo {
            url: first_asset.browser_download_url.clone(),
            filename: Some(first_asset.name.clone()),
            description: Some(format!(
                "{}/{} - Release {} ({} assets available)",
                owner,
                repo_name,
                release.tag_name,
                release.assets.len()
            )),
            auth_token: self.token.clone(),
        })
    }
}

impl SiteDownloader for GitHubDownloader {
    async fn get_download_url(&self, input: &str) -> Result<DownloadInfo> {
        let parts: Vec<&str> = input.split('/').collect();

        if parts.len() < 2 {
            return Err(DownloadError::InvalidUrl(
                "Format must be 'owner/repo[/asset_name]'".into(),
            ));
        }

        let owner = parts[0];
        let repo = parts[1];
        let asset_filter = parts.get(2).copied();

        let api_url = format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            owner, repo
        );
        let release = self.fetch_release(&api_url).await?;

        let asset = if let Some(filter) = asset_filter {
            release
                .assets
                .iter()
                .find(|a| a.name.contains(filter))
                .ok_or_else(|| {
                    DownloadError::InvalidUrl(format!("No asset matching '{}' found", filter))
                })?
        } else {
            release
                .assets
                .first()
                .ok_or_else(|| DownloadError::InvalidUrl("No assets found in release".into()))?
        };

        Ok(DownloadInfo {
            url: asset.browser_download_url.clone(),
            filename: Some(asset.name.clone()),
            description: Some(format!(
                "{}/{} - Release {} ({})",
                owner,
                repo,
                release.tag_name,
                release.name.unwrap_or_else(|| "Unknown".to_string())
            )),
            auth_token: self.token.clone(),
        })
    }

    fn site_id(&self) -> &str {
        "github"
    }
}
