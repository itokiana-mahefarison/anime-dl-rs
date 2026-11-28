use reqwest::Client;
use scraper::{Html, Selector};
use std::collections::HashSet;

use crate::config::Language;
use super::{AnimeItem, EpisodeItem, SeasonItem};

pub fn is_anime_series_url(url: &str) -> bool {
    let clean = url.trim_end_matches('/');
    if let Some(pos) = clean.find("/anime/") {
        let remainder = &clean[pos + "/anime/".len()..];
        !remainder.is_empty() && !remainder.contains('/') && remainder != "feed"
    } else {
        false
    }
}

#[derive(Clone)]
pub struct VoirAnime {
    client: Client,
}

impl VoirAnime {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .build()
            .unwrap_or_default();
        Self { client }
    }

    pub fn name(&self) -> &str {
        "voir-anime"
    }

    pub fn parse_asp_search_html(&self, html: &str, default_lang: Language) -> Vec<AnimeItem> {
        let document = Html::parse_document(html);
        let link_selector = Selector::parse("a.asp_res_url, .asp_content h3 a, .item h3 a").unwrap();

        let mut results = Vec::new();
        let mut seen_urls = HashSet::new();

        for element in document.select(&link_selector) {
            if let Some(href) = element.value().attr("href") {
                let clean_href = href.trim();
                if is_anime_series_url(clean_href) && !seen_urls.contains(clean_href) {
                    let title = element.text().collect::<Vec<_>>().join(" ").trim().to_string();
                    if !title.is_empty() {
                        let language = if clean_href.ends_with("-vf/") || clean_href.contains("-vf") || title.to_uppercase().contains("VF") {
                            Language::VF
                        } else {
                            default_lang
                        };

                        results.push(AnimeItem {
                            title,
                            url: clean_href.to_string(),
                            language,
                        });
                        seen_urls.insert(clean_href.to_string());
                    }
                }
            }
        }

        results
    }

    pub fn parse_search_html(&self, html: &str) -> Vec<AnimeItem> {
        let document = Html::parse_document(html);
        let link_selector = Selector::parse(".post-title a, h3.h4 a, .tab-summary h3 a, .c-tabs-item__content a, a").unwrap();

        let mut results = Vec::new();
        let mut seen_urls = HashSet::new();

        for element in document.select(&link_selector) {
            if let Some(href) = element.value().attr("href") {
                let clean_href = href.trim();
                if is_anime_series_url(clean_href) && !seen_urls.contains(clean_href) {
                    let title = element.text().collect::<Vec<_>>().join(" ").trim().to_string();
                    if !title.is_empty() && title.len() > 2 {
                        let language = if clean_href.ends_with("-vf/") || clean_href.contains("-vf-") || clean_href.contains("-vf/") || title.to_uppercase().contains("VF") {
                            Language::VF
                        } else {
                            Language::VOSTFR
                        };

                        results.push(AnimeItem {
                            title,
                            url: clean_href.to_string(),
                            language,
                        });
                        seen_urls.insert(clean_href.to_string());
                    }
                }
            }
        }

        results
    }

    pub fn parse_episodes_html(&self, html: &str) -> Vec<EpisodeItem> {
        let document = Html::parse_document(html);
        let link_selector = Selector::parse("li.wp-manga-chapter > a").unwrap();

        let mut episodes = Vec::new();
        let mut seen = HashSet::new();

        for el in document.select(&link_selector) {
            if let Some(href) = el.value().attr("href") {
                if !seen.contains(href) {
                    let title = el.text().collect::<Vec<_>>().join(" ").trim().to_string();
                    let number = self.extract_episode_number(&title).unwrap_or(episodes.len() + 1);
                    episodes.push(EpisodeItem {
                        number,
                        title,
                        url: href.to_string(),
                    });
                    seen.insert(href.to_string());
                }
            }
        }

        episodes.sort_by_key(|e| e.number);
        episodes
    }

    pub fn extract_episode_number(&self, title: &str) -> Option<usize> {
        let re_lang = regex::Regex::new(r"(?i)-(\d+)-(?:vostfr|vf)").unwrap();
        if let Some(caps) = re_lang.captures(title) {
            if let Ok(num) = caps.get(1)?.as_str().parse::<usize>() {
                return Some(num);
            }
        }

        let re = regex::Regex::new(r"(?i)(?:ep|episode|-)\s*(\d+)").ok()?;
        if let Some(caps) = re.captures(title) {
            if let Ok(num) = caps.get(1)?.as_str().parse::<usize>() {
                return Some(num);
            }
        }
        let digits: Vec<usize> = title
            .split(|c: char| !c.is_digit(10))
            .filter_map(|s| s.parse().ok())
            .collect();
        digits.last().copied()
    }

    pub async fn search(&self, query: &str) -> Result<Vec<AnimeItem>, Box<dyn std::error::Error + Send + Sync>> {
        let q = query.trim();
        log::info!("VoirAnime: search query '{}'", q);

        // 1. Direct URL provided
        if q.starts_with("http") {
            let lang = if q.ends_with("-vf/") || q.contains("-vf-") || q.contains("/vf") {
                Language::VF
            } else {
                Language::VOSTFR
            };
            let slug = q.trim_end_matches('/').rsplit('/').next().unwrap_or("anime");
            let title = slug.replace('-', " ");
            log::info!("VoirAnime: direct URL provided: {} (title: {})", q, title);
            return Ok(vec![AnimeItem {
                title,
                url: q.to_string(),
                language: lang,
            }]);
        }

        let mut results = Vec::new();
        let mut seen_urls = HashSet::new();

        // 2. Primary: AJAX Search Pro (asid=3 for VOSTFR, asid=2 for VF)
        for (asid, fallback_lang) in [(3, Language::VOSTFR), (2, Language::VF)] {
            let asid_str = asid.to_string();
            let inst_str = format!("{}_1", asid);
            let params = [
                ("action", "ajaxsearchpro_search"),
                ("aspp", q),
                ("asid", &asid_str),
                ("asp_inst_id", &inst_str),
                ("options", "aspf[vf__1]=vf&asp_gen[]=excerpt&asp_gen[]=content&asp_gen[]=title&filters_initial=1&filters_changed=0&qtranslate_lang=0&current_page_id=73729"),
            ];

            match self.client
                .post("https://voiranime.cx/wp-admin/admin-ajax.php")
                .header("Referer", "https://voiranime.cx/")
                .header("X-Requested-With", "XMLHttpRequest")
                .form(&params)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(html) = resp.text().await {
                        let items = self.parse_asp_search_html(&html, fallback_lang);
                        log::debug!("VoirAnime: ASP (asid={}) returned {} items", asid, items.len());
                        for item in items {
                            if !seen_urls.contains(&item.url) {
                                seen_urls.insert(item.url.clone());
                                results.push(item);
                            }
                        }
                    }
                }
                Ok(resp) => {
                    log::warn!("VoirAnime: ASP (asid={}) request returned HTTP {}", asid, resp.status());
                }
                Err(e) => {
                    log::warn!("VoirAnime: ASP (asid={}) search failed: {}", asid, e);
                }
            }
        }

        // 3. Fallback: standard WP-Manga search URL
        if results.is_empty() {
            log::info!("VoirAnime: falling back to standard search URL for '{}'", q);
            let search_url = format!("https://voiranime.cx/?s={}&post_type=wp-manga", urlencoding::encode(q));
            match self.client.get(&search_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(html) = resp.text().await {
                        let items = self.parse_search_html(&html);
                        log::debug!("VoirAnime: standard search returned {} items", items.len());
                        for item in items {
                            if !seen_urls.contains(&item.url) {
                                seen_urls.insert(item.url.clone());
                                results.push(item);
                            }
                        }
                    }
                }
                Ok(resp) => {
                    log::warn!("VoirAnime: standard search returned HTTP {}", resp.status());
                }
                Err(e) => {
                    log::error!("VoirAnime: standard search request failed: {}", e);
                    return Err(e.into());
                }
            }
        }

        log::info!("VoirAnime: returning {} total search results for '{}'", results.len(), q);
        Ok(results)
    }

    pub async fn get_seasons(&self, anime_url: &str) -> Result<Vec<SeasonItem>, Box<dyn std::error::Error + Send + Sync>> {
        // Voir-Anime catalogues seasons directly as distinct search results.
        Ok(vec![SeasonItem {
            name: "Saison 1".to_string(),
            url: anime_url.to_string(),
        }])
    }

    pub async fn get_episodes(&self, anime_url: &str) -> Result<Vec<EpisodeItem>, Box<dyn std::error::Error + Send + Sync>> {
        let resp = self.client.get(anime_url).send().await?.text().await?;
        Ok(self.parse_episodes_html(&resp))
    }

    pub async fn get_player_iframe(&self, episode_url: &str, preferred_players: &[String]) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let iframes = self.get_player_iframes(episode_url, preferred_players).await?;
        iframes.into_iter().next().ok_or_else(|| "Could not find any working player iframe for this episode.".into())
    }

    pub async fn get_player_iframes(&self, episode_url: &str, preferred_players: &[String]) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
        let mut iframes = Vec::new();
        for player in preferred_players {
            let host_param = match player.as_str() {
                "Stape" | "Streamtape" => "host=LECTEUR%20Stape",
                "VOE" => "host=LECTEUR%20VOE",
                "MOON" => "host=LECTEUR%20MOON",
                "myTV" => "host=LECTEUR%20myTV",
                _ => continue,
            };

            let separator = if episode_url.contains('?') { "&" } else { "?" };
            let target_url = format!("{}{}{}", episode_url, separator, host_param);

            if let Ok(resp) = self.client.get(&target_url).send().await {
                if let Ok(text) = resp.text().await {
                    let document = Html::parse_document(&text);
                    if let Ok(iframe_sel) = Selector::parse("#chapter-video-frame iframe, iframe") {
                        if let Some(iframe) = document.select(&iframe_sel).next() {
                            if let Some(src) = iframe.value().attr("src") {
                                if !src.is_empty() && !iframes.contains(&src.to_string()) {
                                    iframes.push(src.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        if iframes.is_empty() {
            Err("Could not find any working player iframe for this episode.".into())
        } else {
            Ok(iframes)
        }
    }

    pub async fn resolve_video_url(&self, iframe_url: &str) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let resp = self.client.get(iframe_url)
            .header("Referer", "https://voiranime.cx/")
            .send().await?.text().await?;

        let document = Html::parse_document(&resp);
        if let Ok(source_sel) = Selector::parse("video source, source") {
            if let Some(source) = document.select(&source_sel).next() {
                if let Some(src) = source.value().attr("src") {
                    if !src.is_empty() {
                        let final_url = if src.starts_with("//") {
                            format!("https:{}", src)
                        } else {
                            src.to_string()
                        };
                        return Ok(final_url);
                    }
                }
            }
        }

        let re_streamtape = regex::Regex::new(r#"id=['"]robotlink['"][^>]*>([^<]+)<"#).unwrap();
        if let Some(caps) = re_streamtape.captures(&resp) {
            let path = caps.get(1).map_or("", |m| m.as_str()).trim();
            if !path.is_empty() {
                let direct_url = if path.starts_with("http") {
                    path.to_string()
                } else {
                    format!("https:{}", path)
                };
                return Ok(direct_url);
            }
        }

        let re_media = regex::Regex::new(r#"["'](https?://[^"']+\.(?:mp4|m3u8)[^"']*)["']"#).unwrap();
        if let Some(caps) = re_media.captures(&resp) {
            if let Some(url_match) = caps.get(1) {
                return Ok(url_match.as_str().to_string());
            }
        }

        Ok(iframe_url.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_anime_series_url() {
        assert!(is_anime_series_url("https://voiranime.cx/anime/one-piece/"));
        assert!(is_anime_series_url("https://voiranime.cx/anime/solo-leveling-vf/"));
        assert!(is_anime_series_url("https://voiranime.cx/anime/naruto"));

        // Episode URLs must be rejected
        assert!(!is_anime_series_url("https://voiranime.cx/anime/one-piece/special-vostfr-one-piece/"));
        assert!(!is_anime_series_url("https://voiranime.cx/anime/one-piece-kai/one-piece-127-vostfr-1001-1015/"));

        // Feed & non-anime URLs must be rejected
        assert!(!is_anime_series_url("https://voiranime.cx/anime/feed/"));
        assert!(!is_anime_series_url("https://voiranime.cx/anime-genre/action/"));
    }

    #[test]
    fn test_parse_asp_search_html() {
        let scraper = VoirAnime::new();
        let sample_html = r#"
            <div id="asp-res-1343" class="item asp_r_wp-manga">
                <div class="asp_content">
                    <h3><a class="asp_res_url" href="https://voiranime.cx/anime/one-piece/">One Piece</a></h3>
                </div>
            </div>
            <div id="asp-res-1344" class="item asp_r_wp-manga">
                <div class="asp_content">
                    <h3><a class="asp_res_url" href="https://voiranime.cx/anime/one-piece-vf/">One Piece (VF)</a></h3>
                </div>
            </div>
            <div id="asp-res-1345" class="item asp_r_wp-manga">
                <div class="asp_content">
                    <h3><a class="asp_res_url" href="https://voiranime.cx/anime/one-piece/episode-01/">Episode 1</a></h3>
                </div>
            </div>
        "#;

        let results = scraper.parse_asp_search_html(sample_html, Language::VOSTFR);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "One Piece");
        assert_eq!(results[0].language, Language::VOSTFR);
        assert_eq!(results[1].title, "One Piece (VF)");
        assert_eq!(results[1].language, Language::VF);
    }

    #[test]
    fn test_extract_episode_number() {
        let scraper = VoirAnime::new();
        assert_eq!(scraper.extract_episode_number("Episode 12"), Some(12));
        assert_eq!(scraper.extract_episode_number("ep-05-vostfr"), Some(5));
        assert_eq!(scraper.extract_episode_number("solo-leveling-2-13-vf"), Some(13));
    }
}
