//! Tableau de bord des documents (socle 7, DCT-126) : ce qui attend et ce qui bloque. Des nombres seulement, aucun nom.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneBordDocumentsDto {
    /// `pieces_a_controler`, `pieces_en_analyse`, `pieces_ecartees`, `demandes_en_retard`, `signatures_bientot`,
    /// `signatures_sans_suite`, `identite_incomplete`.
    pub code: String,
    pub nombre: i64,
}
