use super::{fixture, scalar};
use crate::{
    db::{parse_time, quick_capture::parse_quick_task, tasks::*, timestamp, Database},
    error::{AppError, Result},
};
use chrono::{DateTime, Duration, Local, TimeZone, Timelike};
use serde_json::{from_value, json, to_value};

#[tokio::test]
async fn sessions_track_time_once_and_allow_unlinked_focus() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(db
        .start_focus_session(Some("sem tarefa".into()), None)
        .await
        .is_err());
    assert!(db.start_focus_session(None, Some(-1)).await.is_err());
    let task = db.create_task(from_value(json!({"title":"Ler"}))?).await?;
    let session = db
        .start_focus_session(Some(task.id.clone()), Some(25))
        .await?;
    assert_eq!(session.planned_min, Some(25));
    assert_eq!(
        db.list_tasks(Default::default(), now()).await?[0].status,
        "doing"
    );
    assert!(db
        .finish_focus_session(&session.id, -1, false)
        .await
        .is_err());
    let result = db.finish_focus_session(&session.id, 20, false).await?;
    assert_eq!(result.session.actual_min, 20);
    assert!(!result.session.completed);
    assert!(result.session.ended_at.is_some());
    assert_eq!(result.task.unwrap().focus_minutes_spent, 20);
    assert!(db
        .finish_focus_session(&session.id, 20, true)
        .await
        .is_err());
    let second = db.start_focus_session(Some(task.id), None).await?;
    let result = db.finish_focus_session(&second.id, 5, true).await?;
    assert_eq!(result.task.unwrap().focus_minutes_spent, 25);
    assert!(result.session.completed);
    let free = db.start_focus_session(None, None).await?;
    assert!(db
        .finish_focus_session(&free.id, 0, false)
        .await?
        .task
        .is_none());
    assert_eq!(db.list_focus_sessions(Some(1)).await?[0].id, free.id);
    assert_eq!(db.list_focus_sessions(None).await?.len(), 3);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_ipc_operations_share_connection_without_lost_updates() -> Result<()> {
    use std::sync::Arc;
    use tokio::{sync::Barrier, task::JoinSet};
    let (_dir, db) = fixture().await?;
    let db = Arc::new(db);
    let task = db
        .create_task(from_value(json!({"title":"Concorrência"}))?)
        .await?;
    let barrier = Arc::new(Barrier::new(16));
    let mut workers = JoinSet::new();
    for i in 0..16 {
        let db = db.clone();
        let id = task.id.clone();
        let barrier = barrier.clone();
        workers.spawn(async move {
            barrier.wait().await;
            let session = db.start_focus_session(Some(id), Some(10)).await?;
            let note = db
                .create_note(from_value(json!({"content":format!("Nota {i}")}))?)
                .await?;
            db.promote_note_to_task(&note.id, Default::default())
                .await?;
            db.finish_focus_session(&session.id, 10, true).await?;
            db.search_fts("nota", 100).await?;
            Ok::<_, AppError>(())
        });
    }
    while let Some(result) = workers.join_next().await {
        result.unwrap()?;
    }
    assert_eq!(db.list_focus_sessions(None).await?.len(), 16);
    assert_eq!(db.search_fts("nota", 100).await?.len(), 32);
    assert_eq!(
        scalar(&db, "SELECT sum(focus_minutes_spent) FROM tasks").await?,
        160
    );
    Ok(())
}

#[test]
fn parser_extracts_tokens_anywhere_without_changing_other_words() {
    let task = parse_quick_task("  @FACULDADE  Resolver  !Alta lista #cálculo-1  /entrega hoje");
    assert_eq!(task.title, "Resolver lista hoje");
    assert_eq!(task.context, Some(TaskContext::Faculdade));
    assert_eq!(task.priority, Some(TaskPriority::Alta));
    assert_eq!(task.subject.as_deref(), Some("cálculo-1"));
    assert_eq!(task.kind, Some(TaskKind::Entrega));
    let task = parse_quick_task("/PROVA #São_Paulo !MÉDIA Revisar @trabalho");
    assert_eq!(task.title, "Revisar");
    assert_eq!(task.subject.as_deref(), Some("São_Paulo"));
    assert_eq!(task.kind, Some(TaskKind::Prova));
    assert_eq!(task.context, Some(TaskContext::Trabalho));
    assert_eq!(task.priority, Some(TaskPriority::Media));
    assert_eq!(
        parse_quick_task("!media a").priority,
        Some(TaskPriority::Media)
    );
    assert_eq!(
        parse_quick_task(" # #a? !ok texto@pessoal /outro ").title,
        "# #a? !ok texto@pessoal /outro"
    );
}

#[tokio::test]
async fn quick_capture_persists_each_mode_and_checks_event_range() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let input = from_value(
        json!({"mode":"task","text":"@pessoal Escrever !baixa /tarefa #Livro","nextAction":"Abrir rascunho","dueAt":due(17,12,0)}),
    )?;
    let task = to_value(db.quick_capture_submit(input).await?)?;
    assert_eq!(task["mode"], "task");
    assert_eq!(task["task"]["priority"], "baixa");
    assert_eq!(task["task"]["nextAction"], "Abrir rascunho");
    assert_eq!(titles(&db, "today").await?, ["Escrever"]);
    let input = from_value(json!({"mode":"note","text":"Ideia #literal"}))?;
    let note = to_value(db.quick_capture_submit(input).await?)?;
    assert_eq!(note["mode"], "note");
    assert_eq!(
        db.list_notes(false, None, None).await?[0].content,
        "Ideia #literal"
    );
    let input = from_value(json!({"mode":"event","text":"Aula"}))?;
    let event = to_value(db.quick_capture_submit(input).await?)?;
    assert_eq!(event["mode"], "event");
    let start = parse_time(event["event"]["startAt"].as_str().unwrap())?;
    let end = parse_time(event["event"]["endAt"].as_str().unwrap())?;
    assert_eq!(start.with_timezone(&Local).minute(), 0);
    assert_eq!(end - start, Duration::hours(1));
    let input = from_value(
        json!({"mode":"event","text":"  Encontro ","startAt":due(18,0,0),"endAt":due(19,0,0),"allDay":true}),
    )?;
    let event = to_value(db.quick_capture_submit(input).await?)?;
    assert_eq!(event["event"]["allDay"], true);
    assert_eq!(
        event["event"]["startAt"],
        timestamp(parse_time(&due(18, 0, 0))?)
    );
    assert_eq!(scalar(&db,"SELECT count(*) FROM calendar_events WHERE source='local' AND title='Encontro' AND all_day=1").await?,1);
    for invalid in [
        json!({"mode":"task","text":"!alta /prova"}),
        json!({"mode":"event","text":" "}),
        json!({"mode":"event","text":"Inverso","startAt":due(18,0,0),"endAt":due(17,0,0)}),
    ] {
        assert!(db.quick_capture_submit(from_value(invalid)?).await.is_err());
    }
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM calendar_events").await?,
        2
    );
    Ok(())
}

fn now() -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 12, 17, 14, 15, 16).unwrap()
}

fn due(day: u32, hour: u32, minute: u32) -> String {
    Local
        .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
        .unwrap()
        .to_rfc3339()
}

async fn titles(db: &Database, view: &str) -> Result<Vec<String>> {
    let filter = from_value(json!({"view":view}))?;
    Ok(db
        .list_tasks(filter, now())
        .await?
        .into_iter()
        .map(|t| t.title)
        .collect())
}

#[tokio::test]
async fn task_crud_validates_input_and_distinguishes_null_from_omitted() -> Result<()> {
    let (_dir, db) = fixture().await?;
    for key in ["context", "priority", "kind", "status"] {
        let invalid = json!({"title":"Teste", (key):"inválido"});
        assert!(from_value::<CreateTaskInput>(invalid.clone()).is_err());
        assert!(from_value::<UpdateTaskInput>(invalid).is_err());
    }
    for bad in [
        json!({"title":" \t"}),
        json!({"title":"x","estimateMin":-1}),
        json!({"title":"x","dueAt":"ontem"}),
    ] {
        assert!(matches!(
            db.create_task(from_value(bad)?).await,
            Err(AppError::Validation(_))
        ));
    }
    let task = db
        .create_task(from_value(json!({"title":"  Começar  "}))?)
        .await?;
    assert_eq!(
        to_value(&task)?,
        json!({
            "id":task.id, "title":"Começar", "context":"pessoal", "kind":"tarefa",
            "priority":"media","status":"todo","nextAction":null,"subject":null,"dueAt":null,
            "estimateMin":null,"createdAt":task.created_at,"completedAt":null,"focusMinutesSpent":0
        })
    );
    let id = &task.id;
    for bad in [json!({"title":"  "}), json!({"estimateMin":-2})] {
        assert!(db.update_task(id, from_value(bad)?).await.is_err());
    }
    let edited = db.update_task(id, from_value(json!({
        "title":"Revisar", "nextAction":"Abrir lista","subject":"Cálculo", "dueAt":"2026-12-17T10:00:00-03:00",
        "estimateMin":0, "status":"done", "kind":"prova", "priority":"alta", "context":"faculdade"
    }))?).await?;
    assert_eq!(edited.due_at.as_deref(), Some("2026-12-17T13:00:00.000Z"));
    assert_eq!(edited.estimate_min, Some(0));
    parse_time(edited.completed_at.as_deref().unwrap())?;
    let partial = db
        .update_task(id, from_value(json!({"nextAction":null,"dueAt":null}))?)
        .await?;
    assert_eq!(partial.completed_at, edited.completed_at);
    assert!(partial.next_action.is_none() && partial.due_at.is_none());
    assert_eq!(partial.subject.as_deref(), Some("Cálculo"));
    let reopened = db
        .update_task(
            id,
            from_value(json!({"status":"doing","subject":null,"estimateMin":null}))?,
        )
        .await?;
    assert!(
        reopened.completed_at.is_none()
            && reopened.subject.is_none()
            && reopened.estimate_min.is_none()
    );
    assert_eq!(titles(&db, "today").await?, ["Revisar"]);
    db.delete_task(id).await?;
    assert!(titles(&db, "all").await?.is_empty());
    assert!(matches!(
        db.delete_task(id).await,
        Err(AppError::NotFound(_))
    ));
    Ok(())
}

#[tokio::test]
async fn local_views_and_focus_observe_midnight_priority_and_limits() -> Result<()> {
    let (_dir, db) = fixture().await?;
    for data in [
        json!({"title":"Ontem", "dueAt":due(16,23,59),"status":"doing"}),
        json!({"title":"Cedinho","dueAt":due(17,0,0),"priority":"alta"}),
        json!({"title":"Tarde","dueAt":due(17,23,59),"priority":"alta","context":"trabalho"}),
        json!({"title":"Média","dueAt":due(17,8,0)}),
        json!({"title":"Baixa","dueAt":due(17,7,0),"priority":"baixa"}),
        json!({"title":"Sem prazo","status":"doing","priority":"baixa"}),
        json!({"title":"Foco","status":"doing","dueAt":due(17,6,0),"priority":"baixa"}),
        json!({"title":"Solta"}),
        json!({"title":"Amanhã","dueAt":due(18,0,0)}),
        json!({"title":"Urgente","dueAt":due(18,0,0),"priority":"alta"}),
        json!({"title":"Sétimo","dueAt":due(24,23,59)}),
        json!({"title":"Oitavo","dueAt":due(25,0,0)}),
        json!({"title":"Concluída","status":"done","dueAt":due(16,1,0)}),
        json!({"title":"Outra","status":"done","dueAt":due(17,1,0)}),
    ] {
        db.create_task(from_value(data)?).await?;
    }
    assert_eq!(
        titles(&db, "today").await?,
        ["Cedinho", "Tarde", "Média", "Sem prazo", "Foco", "Baixa"]
    );
    assert_eq!(titles(&db, "overdue").await?, ["Ontem"]);
    assert_eq!(
        titles(&db, "upcoming").await?,
        ["Urgente", "Amanhã", "Sétimo"]
    );
    assert_eq!(titles(&db, "done").await?, ["Outra", "Concluída"]);
    assert_eq!(titles(&db, "all").await?.len(), 12);
    let filter = from_value(json!({"context":"trabalho","view":"today"}))?;
    assert_eq!(db.list_tasks(filter, now()).await?[0].title, "Tarde");
    for (limit, count) in [(None, 5), (Some(10), 5), (Some(4), 4), (Some(1), 3)] {
        let summary = db.list_today_focus(limit, now()).await?;
        assert_eq!((summary.today_total, summary.overdue_count), (6, 1));
        assert_eq!(summary.tasks.len(), count);
        assert_eq!(
            summary
                .tasks
                .iter()
                .take(3)
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            ["Foco", "Sem prazo", "Cedinho"]
        );
        assert!(summary.tasks.iter().all(|t| t.title != "Ontem"));
    }
    Ok(())
}

#[tokio::test]
async fn sweep_batches_reschedule_finish_delete_and_roll_back() -> Result<()> {
    let (_dir, db) = fixture().await?;
    for (action, day) in [
        ("today", 17),
        ("tomorrow", 18),
        ("next_week", 24),
        ("done", 0),
        ("delete", 0),
    ] {
        let mut ids = Vec::new();
        for title in ["Um", "Dois"] {
            ids.push(
                db.create_task(from_value(json!({"title":title,"dueAt":due(16,20,0)}))?)
                    .await?
                    .id,
            );
        }
        let bad = from_value(json!({"taskIds":[ids[0],"inexistente"],"action":action}))?;
        assert!(db.sweep_overdue_tasks(bad, now()).await.is_err());
        assert_eq!(titles(&db, "overdue").await?.len(), 2);
        let input = from_value(json!({"taskIds":ids,"action":action}))?;
        let tasks = db.sweep_overdue_tasks(input, now()).await?;
        assert!(titles(&db, "overdue").await?.is_empty());
        if action == "delete" {
            assert!(tasks.is_empty());
            assert_eq!(scalar(&db, "SELECT count(*) FROM tasks").await?, 8);
            continue;
        }
        assert_eq!(tasks.len(), 2);
        for task in tasks {
            if action == "done" {
                assert_eq!(task.status, "done");
                assert_eq!(task.completed_at, Some(timestamp(now().to_utc())));
            } else {
                assert_ne!(task.status, "done");
                assert_eq!(task.due_at, Some(timestamp(parse_time(&due(day, 23, 59))?)));
            }
        }
        let stale = from_value(json!({"taskIds":ids,"action":"delete"}))?;
        assert!(db.sweep_overdue_tasks(stale, now()).await.is_err());
    }
    Ok(())
}

#[tokio::test]
async fn note_crud_literal_search_pinning_and_archive() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(db
        .create_note(from_value(json!({"content":"  "}))?)
        .await
        .is_err());
    let note = db
        .create_note(from_value(json!({"content":" Ideia ", "tags":["curso"]}))?)
        .await?;
    assert_eq!(note.content, "Ideia");
    assert_eq!(note.tags, ["curso"]);
    db.create_note(from_value(json!({"content":"Segunda"}))?)
        .await?;
    db.create_task(from_value(json!({"title":"Reunião OR revisão"}))?)
        .await?;
    let input =
        from_value(json!({"content":"Reunião OR revisão", "pinned":true,"tags":["pauta"]}))?;
    let pinned = db.update_note(&note.id, input).await?;
    assert!(pinned.pinned);
    assert_eq!(pinned.tags, ["pauta"]);
    assert!(pinned.updated_at >= note.updated_at);
    assert_eq!(db.list_notes(false, None, Some(1)).await?[0].id, note.id);
    let search = Some("reuniao OR #rev*".to_string());
    assert_eq!(db.list_notes(false, search.clone(), None).await?.len(), 1);
    assert!(db
        .list_notes(false, Some("*".into()), None)
        .await?
        .is_empty());
    assert!(db
        .update_note(&note.id, from_value(json!({"content":"\t"}))?)
        .await
        .is_err());
    db.update_note(&note.id, from_value(json!({"archived":true}))?)
        .await?;
    assert!(db.list_notes(false, search.clone(), None).await?.is_empty());
    assert!(db.list_notes(true, search, None).await?[0].archived);
    db.delete_note(&note.id).await?;
    assert_eq!(db.list_notes(true, None, None).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn promotion_is_atomic_searchable_and_safe_for_unicode() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(matches!(
        db.promote_note_to_task("ausente", Default::default()).await,
        Err(AppError::NotFound(_))
    ));
    let content = format!("\n  {}\nDetalhes", "ç".repeat(150));
    let note = db
        .create_note(from_value(json!({"content":content}))?)
        .await?;
    db.conn
        .lock()
        .await
        .execute_batch(
            "CREATE TRIGGER fail_link BEFORE UPDATE OF promoted_task_id ON notes
        BEGIN SELECT RAISE(ABORT, 'falha'); END;",
        )
        .await?;
    assert!(db
        .promote_note_to_task(&note.id, Default::default())
        .await
        .is_err());
    assert_eq!(scalar(&db, "SELECT count(*) FROM tasks").await?, 0);
    db.conn
        .lock()
        .await
        .execute("DROP TRIGGER fail_link", ())
        .await?;
    let input = from_value(
        json!({"nextAction":"Abrir apostila","kind":"entrega","subject":"Física","context":"faculdade","priority":"alta","dueAt":due(18,13,0)}),
    )?;
    let result = db.promote_note_to_task(&note.id, input).await?;
    assert_eq!(result.task.title, "ç".repeat(120));
    assert_eq!(result.task.kind, "entrega");
    assert_eq!(result.note.promoted_task_id.as_ref(), Some(&result.task.id));
    assert_eq!(
        db.search_fts("apostila fisica", 5).await?[0].entity_id,
        result.task.id
    );
    assert!(db
        .promote_note_to_task(&note.id, Default::default())
        .await
        .is_err());
    db.delete_task(&result.task.id).await?;
    let result = db
        .promote_note_to_task(&note.id, from_value(json!({"title":"Novo título"}))?)
        .await?;
    assert_eq!(result.task.title, "Novo título");
    Ok(())
}
