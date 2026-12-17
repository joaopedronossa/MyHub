use super::{fetch, invalid_response, MediaClients};
use crate::error::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookSearchHit {
    pub external_id: String,
    pub title: String,
    pub author: Option<String>,
    pub year: Option<i64>,
    pub pages: Option<i64>,
    pub cover_url: Option<String>,
    pub external_url: String,
}

#[derive(Deserialize)]
struct Response {
    docs: Vec<Book>,
}

#[derive(Deserialize)]
struct Book {
    key: String,
    title: String,
    author_name: Option<Vec<String>>,
    first_publish_year: Option<i64>,
    number_of_pages_median: Option<i64>,
    cover_i: Option<i64>,
}

pub fn parse_open_library_response(body: &str) -> Result<Vec<BookSearchHit>> {
    let data: Response = serde_json::from_str(body).map_err(|_| invalid_response())?;
    Ok(data
        .docs
        .into_iter()
        .map(|book| BookSearchHit {
            external_url: format!("https://openlibrary.org{}", book.key),
            external_id: book.key,
            title: book.title,
            author: book
                .author_name
                .filter(|names| !names.is_empty())
                .map(|names| names.join(", ")),
            year: book.first_publish_year,
            pages: book.number_of_pages_median.filter(|n| *n > 0),
            cover_url: book
                .cover_i
                .map(|id| format!("https://covers.openlibrary.org/b/id/{id}-M.jpg")),
        })
        .collect())
}

impl MediaClients {
    pub async fn search_books(&self, query: &str, limit: usize) -> Result<Vec<BookSearchHit>> {
        let query = query.trim();
        let limit = limit.min(20);
        let request = self
            .http
            .get("https://openlibrary.org/search.json")
            .query(&[
                ("q", query),
                ("limit", &limit.to_string()),
                (
                    "fields",
                    "key,title,author_name,first_publish_year,number_of_pages_median,cover_i",
                ),
            ]);
        self.books
            .search(
                query,
                limit,
                fetch(request, None),
                parse_open_library_response,
            )
            .await
    }
}

#[test]
fn maps_books_and_missing_metadata() -> Result<()> {
    let books = parse_open_library_response(
        r#"{"docs":[
        {"key":"/works/OL1W","title":"Livro","author_name":["Ana","Bia"],"first_publish_year":2020,
         "number_of_pages_median":182,"cover_i":42},{"key":"/works/OL2W","title":"Outro"}]}"#,
    )?;
    assert_eq!(
        serde_json::to_value(&books[0])?,
        serde_json::json!({
            "externalId":"/works/OL1W","title":"Livro","author":"Ana, Bia","year":2020,"pages":182,
            "coverUrl":"https://covers.openlibrary.org/b/id/42-M.jpg","externalUrl":"https://openlibrary.org/works/OL1W"
        })
    );
    assert!(books[1].cover_url.is_none() && books[1].author.is_none());
    assert!(parse_open_library_response("invalid").is_err());
    Ok(())
}
