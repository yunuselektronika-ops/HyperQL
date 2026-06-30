// ======================================================================
// HyperQL Vector + AI Engine
// ======================================================================

#[derive(Debug, Clone)]
pub struct VectorEngine {
    index_type: VectorIndexType,
    dimensions: usize,
    metric: DistanceMetric,
}

#[derive(Debug, Clone)]
pub enum VectorIndexType {
    Flat,        // Brute force (точный, медленный)
    Ivf,         // Inverted File Index (быстрый, приблизительный)
    Hnsw,        // Hierarchical Navigable Small World (быстрый, точный)
}

#[derive(Debug, Clone)]
pub enum DistanceMetric {
    Cosine,
    Euclidean,
    DotProduct,
}

#[derive(Debug, Clone)]
pub struct VectorEmbedding {
    pub id: String,
    pub vector: Vec<f32>,
    pub metadata: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub id: String,
    pub score: f32,
    pub metadata: Option<String>,
}

impl VectorEngine {
    pub fn new(dimensions: usize, index_type: VectorIndexType, metric: DistanceMetric) -> Self {
        VectorEngine {
            index_type,
            dimensions,
            metric,
        }
    }

    /// Векторный поиск по сходству
    pub fn search(&self, query: &[f32], candidates: &[VectorEmbedding], top_k: usize) -> Vec<SearchResult> {
        let mut results: Vec<SearchResult> = candidates.iter()
            .map(|emb| {
                let score = self.compute_similarity(query, &emb.vector);
                SearchResult {
                    id: emb.id.clone(),
                    score,
                    metadata: emb.metadata.clone(),
                }
            })
            .collect();

        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(top_k);
        results
    }

    fn compute_similarity(&self, a: &[f32], b: &[f32]) -> f32 {
        match self.metric {
            DistanceMetric::Cosine => cosine_similarity(a, b),
            DistanceMetric::Euclidean => euclidean_distance(a, b),
            DistanceMetric::DotProduct => dot_product(a, b),
        }
    }

    /// Рекомендуемый индекс по размеру данных
    pub fn recommend_index(row_count: usize) -> VectorIndexType {
        match row_count {
            0..=1000 => VectorIndexType::Flat,
            1001..=100_000 => VectorIndexType::Ivf,
            _ => VectorIndexType::Hnsw,
        }
    }
}

// ======================================================================
// Distance functions
// ======================================================================

fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let dot = dot_product(a, b);
    let norm_a = magnitude(a);
    let norm_b = magnitude(b);
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a * norm_b)
}

fn euclidean_distance(a: &[f32], b: &[f32]) -> f32 {
    let sum: f32 = a.iter().zip(b.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum();
    1.0 / (1.0 + sum.sqrt()) // Normalize to 0..1 similarity
}

fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn magnitude(v: &[f32]) -> f32 {
    v.iter().map(|x| x.powi(2)).sum::<f32>().sqrt()
}

/// Embedding generator stub (for future AI integration)
pub fn generate_embedding(_text: &str) -> Vec<f32> {
    // В v0.4: вызов AI модели (ONNX, OpenAI API)
    vec![0.1; 384] // placeholder embedding
}

// ======================================================================
// HyperQL AI Search
// ======================================================================

/// SEARCH documents BY similarity TO "query" LIMIT n
pub struct AISearch {
    engine: VectorEngine,
    documents: Vec<VectorEmbedding>,
}

impl AISearch {
    pub fn new(dimensions: usize) -> Self {
        AISearch {
            engine: VectorEngine::new(
                dimensions,
                VectorIndexType::Hnsw,
                DistanceMetric::Cosine,
            ),
            documents: Vec::new(),
        }
    }

    pub fn index_document(&mut self, id: &str, text: &str, metadata: Option<String>) {
        let embedding = generate_embedding(text);
        self.documents.push(VectorEmbedding {
            id: id.to_string(),
            vector: embedding,
            metadata,
        });
    }

    pub fn search(&self, query: &str, top_k: usize) -> Vec<SearchResult> {
        let query_embedding = generate_embedding(query);
        self.engine.search(&query_embedding, &self.documents, top_k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cosine_similarity_identical() {
        let v = vec![1.0, 0.0, 0.0];
        let sim = cosine_similarity(&v, &v);
        assert!((sim - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_cosine_similarity_orthogonal() {
        let a = vec![1.0, 0.0];
        let b = vec![0.0, 1.0];
        let sim = cosine_similarity(&a, &b);
        assert!((sim - 0.0).abs() < 0.001);
    }

    #[test]
    fn test_search_returns_top_k() {
        let engine = VectorEngine::new(3, VectorIndexType::Flat, DistanceMetric::Cosine);
        let candidates = vec![
            VectorEmbedding { id: "1".into(), vector: vec![1.0, 0.0, 0.0], metadata: None },
            VectorEmbedding { id: "2".into(), vector: vec![0.0, 1.0, 0.0], metadata: None },
            VectorEmbedding { id: "3".into(), vector: vec![0.0, 0.0, 1.0], metadata: None },
        ];
        let query = vec![1.0, 0.0, 0.0];
        let results = engine.search(&query, &candidates, 2);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, "1");
    }

    #[test]
    fn test_recommend_index() {
        assert!(matches!(VectorEngine::recommend_index(100), VectorIndexType::Flat));
        assert!(matches!(VectorEngine::recommend_index(10_000), VectorIndexType::Ivf));
        assert!(matches!(VectorEngine::recommend_index(1_000_000), VectorIndexType::Hnsw));
    }
}
