package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Compétences de l'enfant, côté famille (socle 22 : positionnements C2) ----------
// Source : `ent-db/src/competences_c2.rs` (`PositionnementVue`), `GET /competences/eleves/{id}/positionnements`.
// **Lecture seule**. Le serveur ne rend à la famille que ce qui est publié, annulé exclu, avec le libellé famille, et
// seulement si le lien porte le droit de voir les notes (R-C6, R-C7) : sinon « introuvable ». Aucune lecture ne passe par
// le cache hors ligne.

@Serializable
data class PositionnementCompetence(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("element_libelle") val elementLibelle: String,
    val composante: String? = null,
    /** Date ISO `2026-11-20`. */
    val date: String,
    val statut: String,
    @SerialName("niveau_code") val niveauCode: String? = null,
    @SerialName("niveau_libelle") val niveauLibelle: String? = null,
    @SerialName("annule_le") val annuleLe: String? = null,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object CompetencesFamille {
    const val PREFIXE_CHEMINS = "/competences/"

    const val MENTION = "Seuls les positionnements publiés par l'établissement s'affichent."

    fun libelleStatut(s: String) = when (s) {
        "non_evalue" -> "Non évalué"
        "absent" -> "Absent"
        "dispense" -> "Dispensé"
        "non_evaluable" -> "Non évaluable"
        else -> s
    }

    /** Niveau atteint, sinon situation (absent, dispensé…). */
    fun resultat(p: PositionnementCompetence): String =
        p.niveauLibelle?.takeIf { it.isNotBlank() } ?: p.niveauCode?.takeIf { it.isNotBlank() } ?: libelleStatut(p.statut)

    /** Du plus récent au plus ancien, annulés exclus (le serveur les exclut déjà). */
    fun ordonner(l: List<PositionnementCompetence>): List<PositionnementCompetence> =
        l.filter { it.annuleLe == null }.sortedByDescending { it.date }

    fun detail(p: PositionnementCompetence): String {
        val d = p.date.take(10).split('-')
        val date = if (d.size == 3) "${d[2]}/${d[1]}/${d[0]}" else p.date
        return listOfNotNull(p.composante?.trim()?.takeIf { it.isNotEmpty() }, date).joinToString(" · ")
    }
}

/** `GET /competences/eleves/{id}/positionnements`. */
suspend fun ApiClient.positionnementsEleve(eleveId: String): List<PositionnementCompetence> =
    get("/competences/eleves/${ApiClient.seg(eleveId)}/positionnements", ListSerializer(PositionnementCompetence.serializer()))

// ---------- Bilan de fin de cycle (socle 22, C4) : visé ou validé seulement, côté famille ----------

@Serializable
data class ComposanteBilan(val composante: String, val niveau: Int)

@Serializable
data class BilanCycle(
    val id: String,
    val cycle: Int,
    val synthese: String,
    val composantes: List<ComposanteBilan> = emptyList(),
    @SerialName("pris_connaissance") val prisConnaissance: Boolean = false,
)

object BilansCycle {
    const val TITRE = "Bilan de fin de cycle"
    const val BOUTON = "J'en ai pris connaissance"
    const val PRIS = "Vous avez pris connaissance de ce bilan."

    fun libelleComposante(code: String) = when (code) {
        "CPD_FRA" -> "Langue française, à l'oral et à l'écrit"
        "CPD_ETR" -> "Langue étrangère ou régionale"
        "CPD_SCI" -> "Langages mathématiques, scientifiques et informatiques"
        "CPD_ART" -> "Langages des arts et du corps"
        "MET_APP" -> "Méthodes et outils pour apprendre"
        "FRM_CIT" -> "Formation de la personne et du citoyen"
        "SYS_NAT" -> "Systèmes naturels et techniques"
        "REP_MND" -> "Représentations du monde et activité humaine"
        else -> code
    }

    fun libelleNiveau(n: Int) = when (n) {
        1 -> "Maîtrise insuffisante"
        2 -> "Maîtrise fragile"
        3 -> "Maîtrise satisfaisante"
        4 -> "Très bonne maîtrise"
        else -> "—"
    }
}

/** `GET /evaluations/eleves/{id}/bilans-cycle`. */
suspend fun ApiClient.bilansCycle(eleveId: String): List<BilanCycle> =
    get("/evaluations/eleves/${ApiClient.seg(eleveId)}/bilans-cycle", ListSerializer(BilanCycle.serializer()))

suspend fun ApiClient.bilanPrendreConnaissance(eleveId: String, bilanId: String) =
    postSansReponse("/evaluations/eleves/${ApiClient.seg(eleveId)}/bilans-cycle/${ApiClient.seg(bilanId)}/connaissance", "{}")

/** Compétences de l'enfant (socle 22) : positionnements publiés ; lecture, pour la famille. */
val MODULE_COMPETENCES = Module("COMPETENCES", "Compétences", 203, "valide")

val DECLARATION_COMPETENCES = declarer(MODULE_COMPETENCES) { it.profil == Profil.FAMILLE }
