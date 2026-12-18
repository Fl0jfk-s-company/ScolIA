package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// ---------- Dossier d'assiduité vu par la famille (socle 12, lot AS9b) ----------
// Sources : `ent-db/src/assiduite_as9.rs` (`DossierFamilleVue`, `EvenementFamilleVue`), route
// `GET /moi/eleves/{eleve_id}/dossier-assiduite`. Lecture seule : le serveur ne renvoie que les lignes que la vie scolaire a
// ouvertes à la famille (jamais une note interne, jamais l'auteur) et refuse (403) un compte sans lien avec l'élève.
// Tout le reste (saisie, annulation, clôture, signalements) reste sur le web (D-003).

@Serializable
data class EvenementDossierFamille(
    @SerialName("type") val type: String = "",
    @SerialName("type_libelle") val typeLibelle: String = "",
    val libelle: String = "",
    val echeance: String? = null,
    val jour: String = "",
)

@Serializable
data class DossierAssiduiteFamille(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_prenom") val elevePrenom: String = "",
    @SerialName("eleve_nom") val eleveNom: String = "",
    @SerialName("annee_scolaire") val anneeScolaire: String = "",
    val evenements: List<EvenementDossierFamille> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). */
object DossierAssiduite {
    const val MESSAGE_VIDE = "Aucun échange n'est consigné dans le dossier d'assiduité cette année."

    /** « 2026-10-05 » → « 05/10/2026 » ; une date illisible est rendue telle quelle. */
    fun date(iso: String): String {
        val m = Regex("^(\\d{4})-(\\d{2})-(\\d{2})").find(iso) ?: return iso
        return "${m.groupValues[3]}/${m.groupValues[2]}/${m.groupValues[1]}"
    }

    /** Ligne de chronologie : « 05/10/2026 · Entretien : texte (échéance 20/10/2026) ». */
    fun ligne(e: EvenementDossierFamille): String {
        val base = "${date(e.jour)} · ${e.typeLibelle} : ${e.libelle}"
        return e.echeance?.let { "$base (échéance ${date(it)})" } ?: base
    }

    /** Plus récent d'abord ; à jour égal, l'ordre reçu est gardé. */
    fun chronologie(d: DossierAssiduiteFamille): List<EvenementDossierFamille> = d.evenements.sortedByDescending { it.jour }

    fun titre(d: DossierAssiduiteFamille) = "${d.elevePrenom} · année ${d.anneeScolaire}".trim()
}

suspend fun ApiClient.dossierAssiduiteFamille(eleveId: String): DossierAssiduiteFamille =
    get("/moi/eleves/${ApiClient.seg(eleveId)}/dossier-assiduite", DossierAssiduiteFamille.serializer())
