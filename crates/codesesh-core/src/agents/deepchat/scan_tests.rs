use super::*;
#[test]
fn structured_blocks_override_stale_json_and_usage_is_counted_once() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("app_db");
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("agent.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("fixture.sql")).unwrap();
    db.execute_batch(r#"
      INSERT INTO new_sessions (id,agent_id,title,project_dir) VALUES ('s','deepchat','Session','/work');
      INSERT INTO deepchat_sessions VALUES ('s','claude-sonnet-4-6','anthropic');
      INSERT INTO deepchat_messages (id,session_id,order_seq,role,content,metadata,created_at,updated_at) VALUES
        ('u','s',1,'user','{"text":"stale"}','{}',1000,3000),
        ('a','s',2,'assistant','[]','{"inputTokens":9999,"outputTokens":9999}',1000,3000);
      INSERT INTO deepchat_user_messages VALUES ('u','Read file');
      INSERT INTO deepchat_user_message_files VALUES ('u',0,'/work/input.txt','input.txt');
      INSERT INTO deepchat_assistant_blocks (message_id,block_index,block_type,status,text_content,updated_at) VALUES ('a',0,'reasoning_content','success','Inspect',3500),('a',2,'content','success','Done',4000);
      INSERT INTO deepchat_assistant_blocks (message_id,block_index,block_type,status,tool_call_id,tool_name,tool_params,tool_response,updated_at) VALUES ('a',1,'tool_call','success','call','read_file','{"path":"input.txt"}','body',3600);
      INSERT INTO deepchat_usage_stats VALUES ('answer','s','a','claude-sonnet-4-6','anthropic',1300,200,1500,200,100,3000,3000),('compaction','s',NULL,'claude-sonnet-4-6','anthropic',100,10,110,0,0,3500,9000);
    "#).unwrap();
    drop(db);
    let before = std::fs::read(&path).unwrap();
    let parsed = scan(root.path(), &Pricing::bundled()).unwrap();
    crate::pricing::assert_cached_repricing(|pricing| scan(root.path(), pricing).unwrap());
    assert_eq!(std::fs::read(path).unwrap(), before);
    let detail = &parsed[0].detail;
    assert_eq!(detail.head.time_updated, 4000.0);
    assert_eq!(detail.head.stats.total_input_tokens, 1400.0);
    assert_eq!(detail.head.stats.total_tokens, Some(1610.0));
    assert_eq!(detail.messages[0].parts.len(), 2);
    assert_eq!(detail.messages[1].parts.len(), 3);
    assert_eq!(
        detail.messages[1].tokens.as_ref().unwrap().input,
        Some(1300.0)
    );
    assert!(matches!(&detail.messages[0].parts[0],MessagePart::Text{text,..} if text=="Read file"));

    let before = fingerprints(root.path()).unwrap();
    let db = Connection::open(root.path().join("app_db/agent.db")).unwrap();
    db.execute_batch("UPDATE new_sessions SET created_at=1000.125 WHERE id='s'; UPDATE deepchat_messages SET created_at=1000.375,updated_at=3000.625 WHERE id='a'; UPDATE deepchat_assistant_blocks SET text_content='Next',updated_at=4000.875 WHERE message_id='a' AND block_index=2").unwrap();
    let after = fingerprints(root.path()).unwrap();
    assert_ne!(before["s"], after["s"]);
    let (selected, page_fingerprints) = scan_page(
        root.path(),
        &Pricing::bundled(),
        &["s".into()].into_iter().collect(),
    )
    .unwrap();
    assert!(
        matches!(&selected[0].detail.messages[1].parts[2],MessagePart::Text{text,..} if text=="Next")
    );
    assert!(
        enumerate_session_keys(root.path())
            .unwrap()
            .contains(&("s".into(), 4000.875))
    );
    assert_eq!(page_fingerprints.len(), 1);
    assert_eq!(page_fingerprints["s"], after["s"]);
    assert_eq!(selected[0].head.time_created, 1000.125);
    assert_eq!(selected[0].head.time_updated, 4000.875);
    assert_eq!(selected[0].detail.messages[1].time_created, 1000.375);
    assert_eq!(
        selected[0].detail.messages[1].time_completed,
        Some(3000.625)
    );
    db.execute_batch("DELETE FROM new_sessions WHERE id='s'")
        .unwrap();
    assert!(fingerprints(root.path()).unwrap().is_empty());
}

#[test]
fn resolves_imgcache_images_safely_and_links_single_child_subagent_delegations() {
    let root = tempfile::tempdir().unwrap();
    let app_db = root.path().join("app_db");
    let images = root.path().join("images");
    std::fs::create_dir(&app_db).unwrap();
    std::fs::create_dir(&images).unwrap();
    let png_bytes = b"\x89PNG\r\n\x1a\nfake-png";
    std::fs::write(images.join("ok.png"), png_bytes).unwrap();
    std::fs::write(root.path().join("secret.png"), b"outside").unwrap();

    let path = app_db.join("agent.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("fixture.sql")).unwrap();
    db.execute_batch(r#"
      CREATE TABLE live_delegations (
        delegation_id TEXT PRIMARY KEY,
        parent_session_id TEXT NOT NULL,
        child_session_id TEXT
      );
      INSERT INTO new_sessions (id,agent_id,title,project_dir,parent_session_id,is_draft) VALUES
        ('parent','deepchat','Parent','/work',NULL,0),
        ('child-1','deepchat','Child 1','/work',NULL,0),
        ('child-2','deepchat','Child 2','/work','parent',0),
        ('child-draft','deepchat','Child Draft','/work','parent',1);
      INSERT INTO deepchat_messages (id,session_id,order_seq,role,content,metadata,created_at,updated_at) VALUES
        ('u1','parent',1,'user','{"text":"Inspect"}','{}',1000,1000),
        ('a1','parent',2,'assistant','[]','{}',2000,2000),
        ('a2','parent',3,'assistant','[]','{}',3000,3000),
        ('a3','parent',4,'assistant','[]','{}',4000,4000),
        ('cu1','child-1',1,'user','{"text":"Sub 1"}','{}',2100,2100),
        ('cu2','child-2',1,'user','{"text":"Sub 2"}','{}',3100,3100);
      INSERT INTO deepchat_user_messages VALUES ('u1','Inspect'),('cu1','Sub 1'),('cu2','Sub 2');
      INSERT INTO deepchat_assistant_blocks (message_id,block_index,block_type,status,image_mime_type,extra_json,updated_at) VALUES
        ('a1',0,'image','success','image/png','{"imageData":"imgcache://ok.png"}',2000),
        ('a1',1,'image','success','image/png','{"imageData":"imgcache://missing.png"}',2000),
        ('a1',2,'image','success','image/png','{"imageData":"imgcache://../secret.png"}',2000);
      INSERT INTO deepchat_assistant_blocks (message_id,block_index,block_type,status,tool_call_id,tool_name,tool_params,tool_response,updated_at) VALUES
        ('a1',3,'tool_call','success','tc1','deepchat_subagents','{"operation":"spawn"}','{"payload":{"value":{"delegation":{"id":"del-1","childSessionId":null}}}}',2000),
        ('a1',4,'tool_call','success','tc1b','deepchat_subagents','{"operation":"inspect"}','{"payload":{"value":{"delegation":{"id":"del-2","childSessionId":"child-2"}}}}',2000),
        ('a2',0,'tool_call','success','tc2','deepchat_subagents','{"operation":"spawn"}','{"payload":{"value":{"delegation":{"id":"del-1","childSessionId":null}}}}',3000),
        ('a2',1,'tool_call','success','tc3','deepchat_subagents','{"operation":"spawn"}','{"payload":{"value":{"delegation":{"id":"del-2","childSessionId":null}}}}',3000),
        ('a3',0,'tool_call','success','tc4','deepchat_subagents','{"operation":"spawn"}','{"payload":{"value":{"delegation":{"id":"del-draft","childSessionId":null}}}}',4000);
      INSERT INTO live_delegations VALUES ('del-1','parent','child-1'),('del-2','parent','child-2'),('del-draft','parent','child-draft');
    "#).unwrap();
    drop(db);

    let parsed = scan(root.path(), &Pricing::bundled()).unwrap();
    let parent = parsed
        .iter()
        .find(|s| s.head.reference.session_id == "parent")
        .unwrap();
    let child1 = parsed
        .iter()
        .find(|s| s.head.reference.session_id == "child-1")
        .unwrap();
    let a1 = &parent.detail.messages[1];
    let a2 = &parent.detail.messages[2];
    let a3 = &parent.detail.messages[3];
    // Only the valid imgcache file resolves; missing and path-traversal images are omitted.
    assert_eq!(a1.parts.len(), 3);
    assert_eq!(
        a1.parts[0],
        MessagePart::Image {
            url: None,
            data: Some(STANDARD.encode(png_bytes)),
            mime_type: Some("image/png".into()),
            time_created: Some(2000.0),
        }
    );
    // Non-spawn operations (inspect) do not affect single-spawn subagent linking,
    // and unique spawn IDs are preserved even while the child session is still a draft.
    assert_eq!(a1.subagent_id.as_deref(), Some("child-1"));
    assert_eq!(a2.subagent_id, None);
    assert_eq!(a3.subagent_id.as_deref(), Some("child-draft"));
    // Missing new_sessions.parent_session_id falls back to live_delegations in full and selected scans.
    assert_eq!(
        child1
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent")
    );
    let selected_child = scan_selected(
        root.path(),
        &Pricing::bundled(),
        &["child-1".into()].into_iter().collect(),
    )
    .unwrap();
    assert_eq!(selected_child.len(), 1);
    assert_eq!(
        selected_child[0]
            .head
            .parent_reference
            .as_ref()
            .map(|r| r.session_id.as_str()),
        Some("parent")
    );

    // Restoring a missing image on disk changes only the referencing session's fingerprint.
    let before_img = fingerprints(root.path()).unwrap();
    let restored_bytes = b"\x89PNG\r\n\x1a\nrestored";
    std::fs::write(images.join("missing.png"), restored_bytes).unwrap();
    let after_img = fingerprints(root.path()).unwrap();
    assert_ne!(before_img["parent"], after_img["parent"]);
    assert_eq!(before_img["child-1"], after_img["child-1"]);
    let (page_sessions, page_fps) = scan_page(
        root.path(),
        &Pricing::bundled(),
        &["parent".into()].into_iter().collect(),
    )
    .unwrap();
    assert_eq!(page_fps["parent"], after_img["parent"]);
    assert_eq!(page_sessions[0].detail.messages[1].parts.len(), 4);

    // Updating live_delegations invalidates both parent and child session fingerprints.
    let before = fingerprints(root.path()).unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute(
        "UPDATE live_delegations SET child_session_id='child-2' WHERE delegation_id='del-1'",
        [],
    )
    .unwrap();
    drop(db);
    let after = fingerprints(root.path()).unwrap();
    assert_ne!(before["parent"], after["parent"]);
    assert_ne!(before["child-1"], after["child-1"]);
    assert_ne!(before["child-2"], after["child-2"]);
}
