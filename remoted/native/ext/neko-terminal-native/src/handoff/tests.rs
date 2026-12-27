use super::*;
use serde_json::{Value, json};
use tokio::{io::AsyncWriteExt, net::UnixListener};

const ID: &str = "abababab-abab-4bab-8bab-abababababab";
const LINK: &str = "neoko-terminal://open/v1/abababab-abab-4bab-8bab-abababababab";

fn example() -> Value {
    json!({"protocol":"neko-terminal/v1", "request":ID,
        "network":"2", "mesh":"home", "localIp":"10.77.1.2", "ip":"10.77.1.3", "port":32001,
        "local":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "node":"bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "lease":"11111111-1111-4111-8111-111111111111"})
}

#[test]
fn only_the_literal_scheme_and_one_canonical_v4_id() {
    assert_eq!(request(LINK).unwrap().to_string(), ID);
    for bad in [
        LINK.replace("neoko", "neko"),
        LINK.replace("open", "host@open"),
        LINK.replace("/v1/", "/v2/"),
        LINK.replace("/v1/", "/v1/%2f"),
        LINK.replace(ID, &ID.to_uppercase()),
        LINK.replace("-4bab-", "-1bab-"),
        LINK.replace("-8bab-", "-0bab-"),
        LINK.replace('-', ""),
        format!("{LINK}/"),
        format!("{LINK}?cmd=x"),
        format!("{LINK}#node"),
        format!("{LINK}\n"),
    ] {
        assert!(request(&bad).is_none());
    }
}

#[test]
fn descriptor_must_be_bound_to_this_request_and_mesh() {
    let decode = |data: &[u8]| parse(request(LINK).unwrap(), data);
    let good = example();
    let route = decode(good.to_string().as_bytes()).unwrap();
    assert_eq!((route.network, route.mesh.as_str()), (2, "home"));
    assert_eq!(route.remote.to_string(), "10.77.1.3:32001");
    for (field, value) in [
        ("request", good["node"].clone()),
        ("protocol", json!("neko-terminal/v2")),
        ("network", json!("02")),
        ("network", json!("-2")),
        ("mesh", json!(" \t")),
        ("local", good["node"].clone()),
        ("lease", json!(ID.to_uppercase())),
        ("ip", json!("localhost")),
        ("ip", json!("10.77.2.3")),
        ("ip", good["localIp"].clone()),
        ("ip", json!("10.77.1.255")),
        ("localIp", json!("10.77.1.0")),
        ("ip", json!([10, 77, 1, 3])),
        ("port", json!(22)),
        ("port", json!(65536)),
        ("command", json!("whoami")),
        ("token", json!("no")),
        ("user", json!("admin")),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        assert!(decode(bad.to_string().as_bytes()).is_none(), "{field}");
    }
    let dup = good.to_string().replacen('{', r#"{"port":32001,"#, 1);
    assert!(decode(dup.as_bytes()).is_none());
    assert!(decode(format!("{good}{good}").as_bytes()).is_none());
    assert!(decode(&[b' '; LIMIT + 1]).is_none());
}

#[tokio::test]
async fn matching_abstract_socket_and_same_user_do_not_authenticate_ming() {
    let listener = UnixListener::bind(format!("\0ming.neko.{ID}")).unwrap();
    let server = async {
        let (mut conn, _) = listener.accept().await.unwrap();
        let _ = conn.write_all(example().to_string().as_bytes()).await;
    };
    let (result, _) = tokio::join!(receive(LINK), server);
    assert!(result.is_none());
}

#[tokio::test(start_paused = true)]
async fn truncated_unterminated_or_oversized_messages_are_never_accepted() {
    let good = example().to_string().into_bytes();
    for (bytes, close) in [
        (b"{".to_vec(), true),
        (vec![b' '; LIMIT + 1], false),
        (vec![], false),
        (good.clone(), false),
        (good.clone(), true),
    ] {
        let (mut tx, mut rx) = UnixStream::pair().unwrap();
        tx.write_all(&bytes).await.unwrap();
        if close {
            tx.shutdown().await.unwrap();
        }
        let start = tokio::time::Instant::now();
        let result = within_window(read(&mut rx, request(LINK).unwrap())).await;
        assert_eq!(result.is_some(), close && bytes == good);
        // A valid JSON prefix is not a message until EOF. Reject oversize
        // streams immediately, even if the writer never closes its side.
        assert_eq!(start.elapsed() >= WINDOW, !close && bytes.len() <= LIMIT);
    }
}

#[tokio::test(start_paused = true)]
async fn work_completing_on_the_deadline_is_expired() {
    let result = within_window(async {
        tokio::time::advance(WINDOW).await;
        parse(request(LINK).unwrap(), example().to_string().as_bytes())
    })
    .await;
    assert!(result.is_none());
}
