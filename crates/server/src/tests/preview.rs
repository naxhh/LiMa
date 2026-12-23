//! The decimated preview mesh endpoint used by the 3D viewer.

use axum::body::Body;
use axum::http::{Request, StatusCode};

use super::{TestApp, stl, zip};

fn header(bytes: &[u8]) -> (usize, usize) {
    assert!(matches!(&bytes[..4], b"LMP1" | b"LMP2"));
    let vertices = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let indices = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    (vertices, indices)
}

#[tokio::test]
async fn preview_mesh_is_binary_and_cached() {
    let app = TestApp::new().await;
    app.write("lamp/lamp.stl", &stl());
    app.sync("incremental").await;
    let project = app.project_in("lamp").await;
    let detail = app.get(&format!("/api/projects/{project}")).await;
    let asset = detail["assets"][0]["id"].as_str().unwrap().to_string();

    let (status, bytes) = app
        .send_raw(
            Request::get(format!("/api/projects/{project}/assets/{asset}/preview"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (vertices, indices) = header(&bytes);
    assert_eq!(&bytes[..4], b"LMP1", "an STL has no colours");
    assert_eq!(vertices, 3, "one triangle");
    assert_eq!(indices, 3);
    assert_eq!(bytes.len(), 12 + vertices * 6 * 4 + indices * 4);

    // A second request reads the cached bytes.
    let (status, again) = app
        .send_raw(
            Request::get(format!("/api/projects/{project}/assets/{asset}/preview"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, again);
    assert_eq!(
        std::fs::read_dir(app.state.paths.preview_meshes())
            .unwrap()
            .count(),
        1
    );
}

#[tokio::test]
async fn preview_rejects_assets_that_are_not_models() {
    let app = TestApp::new().await;
    app.write("lamp/lamp.stl", &stl());
    app.write("lamp/photo.jpg", b"not really a jpeg");
    app.sync("incremental").await;
    let project = app.project_in("lamp").await;
    let detail = app.get(&format!("/api/projects/{project}")).await;
    let image = detail["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["file_path"] == "photo.jpg")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, body) = app
        .request(
            axum::http::Method::GET,
            &format!("/api/projects/{project}/assets/{image}/preview"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

/// Two triangles, one red and one blue.
const COLOURED_3MF: &[u8] = br##"<model xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02"><resources>
    <m:colorgroup id="5"><m:color color="#FF0000"/><m:color color="#0000FF"/></m:colorgroup>
    <object id="1"><mesh>
      <vertices><vertex x="0" y="0" z="0"/><vertex x="10" y="0" z="0"/><vertex x="0" y="10" z="0"/><vertex x="0" y="0" z="10"/></vertices>
      <triangles><triangle v1="0" v2="1" v3="2" pid="5" p1="0"/><triangle v1="0" v2="1" v3="3" pid="5" p1="1"/></triangles>
    </mesh></object></resources><build><item objectid="1"/></build></model>"##;

#[tokio::test]
async fn coloured_models_get_a_coloured_mesh() {
    let app = TestApp::new().await;
    app.write(
        "dragon/dragon.3mf",
        &zip(&[("3D/3dmodel.model", COLOURED_3MF)]),
    );
    app.write("lamp/lamp.stl", &stl());
    app.sync("incremental").await;

    let preview = |project: String, asset: String, query: &'static str| {
        let app = &app;
        async move {
            app.send_raw(
                Request::get(format!(
                    "/api/projects/{project}/assets/{asset}/preview{query}"
                ))
                .body(Body::empty())
                .unwrap(),
            )
            .await
        }
    };
    let asset_of = |project: String| {
        let app = &app;
        async move {
            let detail = app.get(&format!("/api/projects/{project}")).await;
            detail["assets"][0]["id"].as_str().unwrap().to_string()
        }
    };

    let dragon = app.project_in("dragon").await;
    let dragon_asset = asset_of(dragon.clone()).await;
    let (status, bytes) = preview(dragon.clone(), dragon_asset.clone(), "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&bytes[..4], b"LMP2");
    let (vertices, indices) = header(&bytes);
    assert_eq!(indices, 6, "two triangles");
    assert_eq!(
        bytes.len(),
        12 + vertices * 6 * 4 + vertices * 4 + indices * 4
    );

    // The colours follow the normals: every vertex is red or blue, fully opaque.
    let at = 12 + vertices * 6 * 4;
    for rgba in bytes[at..at + vertices * 4].chunks(4) {
        assert!(
            rgba == [255, 0, 0, 255] || rgba == [0, 0, 255, 255],
            "{rgba:?}"
        );
    }

    // The colour probe: the same mesh for a coloured model, nothing for a plain one.
    let (status, again) = preview(dragon, dragon_asset, "?colour=true").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, again);
    let lamp = app.project_in("lamp").await;
    let lamp_asset = asset_of(lamp.clone()).await;
    let (status, body) = preview(lamp, lamp_asset, "?colour=true").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(body.is_empty());
}
