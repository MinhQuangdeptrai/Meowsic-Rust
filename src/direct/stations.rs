use super::*;

fn page(
    c: &Client,
    path: &str,
    args: &[(&str, String)],
    id: &str,
    cancel: &AtomicBool,
) -> Result<Value> {
    check(cancel)?;
    let r = c
        .get(format!("https://api-v2.soundcloud.com/{path}"))
        .query(args)
        .query(&[("client_id", id)])
        .send()
        .map_err(|_| "Không kết nối được radio SoundCloud")?;
    serde_json::from_slice(&read(r, 6 * 1024 * 1024)?)
        .map_err(|_| "Dữ liệu radio SoundCloud không hợp lệ".into())
}

fn hydrate(c: &Client, urn: &str, id: &str, cancel: &AtomicBool) -> Result<Vec<Value>> {
    let station = page(c, &format!("system-playlists/{urn}"), &[], id, cancel)?;
    let ids: Vec<_> = station["tracks"]
        .as_array()
        .ok_or("Station trống")?
        .iter()
        .filter_map(|v| v["id"].as_u64().or_else(|| v.as_u64()))
        .take(50)
        .collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let arg = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let mut rows = page(c, "tracks", &[("ids", arg)], id, cancel)?;
    let mut by_id = std::collections::HashMap::new();
    for row in rows
        .as_array_mut()
        .ok_or("Thiếu dữ liệu bài hát")?
        .drain(..)
    {
        if let Some(k) = row["id"].as_u64() {
            by_id.insert(k, row);
        }
    }
    Ok(ids.iter().filter_map(|k| by_id.remove(k)).collect())
}

// Treat next_href as an offset hint only. Never follow arbitrary URLs or send
// the client identifier to a host selected by a response.
fn next_offset(v: &Value, last: usize) -> Option<usize> {
    let url = Url::parse(v["next_href"].as_str()?).ok()?;
    url.query_pairs()
        .find(|(k, _)| k == "offset")?
        .1
        .parse::<usize>()
        .ok()
        .filter(|n| *n > last && *n <= 500)
}

pub(crate) fn station(
    v: &Video,
    offset: usize,
    cancel: &AtomicBool,
) -> Result<(Vec<Value>, Vec<Value>, Option<usize>)> {
    let c = client()?;
    let (t, id) = track_info(&c, v, cancel)?;
    let track = t["id"].as_u64().ok_or("Thiếu mã bài SoundCloud")?;
    let urn = format!("soundcloud:system-playlists:track-stations:{track}");
    let station = if offset == 0 {
        hydrate(&c, &urn, &id, cancel).unwrap_or_default()
    } else {
        vec![]
    };
    let mut related = vec![];
    let mut cursor = Some(offset);
    for _ in 0..2 {
        let Some(n) = cursor.take() else { break };
        let Ok(mut data) = page(
            &c,
            &format!("tracks/{track}/related"),
            &[
                ("limit", "20".into()),
                ("offset", n.to_string()),
                ("linked_partitioning", "1".into()),
            ],
            &id,
            cancel,
        ) else {
            break;
        };
        cursor = next_offset(&data, n);
        #[cfg(test)]
        println!(
            "Related offset={n} length={:?} next={cursor:?}",
            data["collection"].as_array().map(Vec::len)
        );
        if let Some(rows) = data["collection"].as_array_mut() {
            related.extend(rows.drain(..).take(20));
        }
    }
    Ok((station, related, cursor))
}

#[test]
fn offsets_advance_and_are_bounded() {
    for (n, expected) in [(20, None), (40, Some(40)), (999, None)] {
        assert_eq!(
            next_offset(
                &serde_json::json!({"next_href":format!("https://api-v2.soundcloud.com/tracks/42/related?offset={n}")}),
                20
            ),
            expected
        );
    }
}
