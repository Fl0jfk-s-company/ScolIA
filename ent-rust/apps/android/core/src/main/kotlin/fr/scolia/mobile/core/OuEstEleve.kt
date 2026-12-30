package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- « Où est… ? », élèves sans cours et changements de dernière minute (socle 10, lot T4) ----------
// Sources : `ent-api/src/edt_s2.rs` (routes), `ent-types/src/edt_t4.rs`. Le serveur décide de tout et journalise
// chaque recherche d'élève. Rien en cache hors ligne.

@Serializable
data class Maintenant(
    /** `en_cours`, `pas_de_cours`, `indisponible`. */
    val etat: String,
    val matiere: String? = null,
    val classe: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
)

@Serializable
data class EleveSansCours(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("eleve_nom") val eleveNom: String = "",
    val classe: String? = null,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
)

@Serializable
data class ChangementAConfirmer(
    @SerialName("modification_id") val modificationId: String,
    @SerialName("type_changement") val typeChangement: String,
    val jour: String,
    @SerialName("heure_debut") val heureDebut: String,
    val classe: String = "",
    @SerialName("matiere_libelle") val matiere: String = "",
    val salle: String? = null,
    @SerialName("vu_le") val vuLe: String? = null,
)

object OuEstEleve {
    val MODULE = Module("OU_EST", "Où est… ?", 82, "calendrier")

    const val DROIT = "edt.maintenant_lire"
    const val DROIT_SANS_COURS = "edt.demain_lire"

    val DECLARATION: DeclarationModule =
        declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement(DROIT) }

    val USAGES = listOf("recherche" to "Recherche", "remise" to "Remise à un adulte", "urgence" to "Urgence", "infirmerie" to "Infirmerie")

    const val JOURNAL = "Chaque recherche est notée (qui, quel élève, pour quoi)."
    const val AUCUN_SANS_COURS = "Aucun élève sans cours aujourd'hui."

    fun phrase(m: Maintenant): String = when (m.etat) {
        "en_cours" -> "En ${m.matiere.orEmpty()} (${m.classe.orEmpty()}), de " +
            "${DemandesEdt.heureCourte(m.heureDebut.orEmpty())} à ${DemandesEdt.heureCourte(m.heureFin.orEmpty())}."
        "pas_de_cours" -> "Pas de cours en ce moment (permanence ou sortie selon son régime)."
        else -> "Information indisponible."
    }

    /** Élèves par plage horaire, sans doublon. */
    fun plages(l: List<EleveSansCours>): List<Pair<String, List<String>>> =
        l.groupBy { it.heureDebut to it.heureFin }
            .toSortedMap(compareBy<Pair<String, String>> { it.first }.thenBy { it.second })
            .map { (h, eleves) ->
                val noms = eleves.map { e -> listOfNotNull(e.eleveNom, e.classe).joinToString(" · ") }.distinct().sorted()
                val s = if (noms.size > 1) "s" else ""
                "${DemandesEdt.heureCourte(h.first)} – ${DemandesEdt.heureCourte(h.second)} (${noms.size} élève$s)" to noms
            }

    fun phraseChangement(c: ChangementAConfirmer): String {
        val quoi = when (c.typeChangement) {
            "intervenant" -> "Remplacement à assurer"
            "changement_lieu" -> "Salle changée"
            "changement_horaire" -> "Horaire changé"
            "deplacement" -> "Cours déplacé"
            else -> "Cours ajouté"
        }
        val salle = c.salle?.takeIf { it.isNotBlank() }?.let { ", salle $it" }.orEmpty()
        return "$quoi : ${c.matiere} ${c.classe}, le ${DemandesEdt.dateFr(c.jour)} à ${DemandesEdt.heureCourte(c.heureDebut)}$salle"
    }
}

suspend fun ApiClient.maintenantEleve(id: String, usage: String): Maintenant =
    get("/edt/maintenant/eleves/${ApiClient.seg(id)}?usage=${ApiClient.q(usage)}", Maintenant.serializer())

suspend fun ApiClient.elevesSansCours(jour: String): List<EleveSansCours> =
    get("/edt/sans-cours?jour=${ApiClient.q(jour)}", ListSerializer(EleveSansCours.serializer()))

suspend fun ApiClient.changementsAConfirmer(): List<ChangementAConfirmer> =
    get("/edt/changements-a-confirmer", ListSerializer(ChangementAConfirmer.serializer()))

suspend fun ApiClient.confirmerChangement(modificationId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/edt/changements-a-confirmer/${ApiClient.seg(modificationId)}/vu", "{}", cle)
}
