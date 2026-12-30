package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters

// ---------- Emploi du temps (socle 10) : ma semaine et demain ----------
// Sources : `ent-api/src/edt_s2.rs` (`/edt/semaine`), `ent-types/src/edt_t4.rs` (`/edt/demain`).
// Le serveur décide de tout : l'appli affiche et gère le 403.

@Serializable
data class SeanceSemaine(
    @SerialName("creneau_id") val creneauId: String,
    val jour: String,
    val classe: String = "",
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    @SerialName("prof_user_id") val profUserId: String = "",
    @SerialName("prof_nom") val profNom: String? = null,
    @SerialName("remplacant_user_id") val remplacantUserId: String? = null,
    @SerialName("remplacant_nom") val remplacantNom: String? = null,
    val salle: String? = null,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    /** `prevue`, `annulee`, `remplacee`, `deplacee` (cours d'origine), `ajoutee` (cours déplacé). */
    val statut: String = "prevue",
    @SerialName("deplace_vers") val deplaceVers: String? = null,
    @SerialName("deplace_depuis") val deplaceDepuis: String? = null,
    /** Absence longue du professeur : remplacement en recherche ou remplaçant, jamais le motif. */
    @SerialName("remplacement_etat") val remplacementEtat: String? = null,
)

@Serializable
data class JourFerme(val jour: String, val libelle: String = "")

@Serializable
data class SemaineEdt(
    val lundi: String,
    @SerialName("semaine_ab") val semaineAb: String? = null,
    @SerialName("jours_fermes") val joursFermes: List<JourFerme> = emptyList(),
    @SerialName("jours_stage") val joursStage: List<String> = emptyList(),
    @SerialName("jours_accueil") val joursAccueil: List<JourFerme> = emptyList(),
    val seances: List<SeanceSemaine> = emptyList(),
)

@Serializable
data class AbsentDemain(
    @SerialName("user_id") val userId: String = "",
    @SerialName("nb_seances") val nbSeances: Long = 0,
    @SerialName("nb_sans_decision") val nbSansDecision: Long = 0,
)

@Serializable
data class SeanceNonAssureeDemain(
    @SerialName("seance_id") val seanceId: String,
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val classe: String = "",
    /** `cours_vacant` ou `non_assuree`. */
    val raison: String = "",
)

@Serializable
data class SalleFermeeDemain(
    @SerialName("salle_id") val salleId: String = "",
    @SerialName("nb_seances_a_deplacer") val nbSeancesADeplacer: Long = 0,
)

@Serializable
data class ChangementsDemain(
    val annulees: Long = 0,
    val deplacees: Long = 0,
    val neutralisees: Long = 0,
    val modifiees: Long = 0,
    val ajoutees: Long = 0,
)

@Serializable
data class PermanenceDemain(
    @SerialName("heure_debut") val heureDebut: String,
    @SerialName("heure_fin") val heureFin: String,
    val effectif: Long = 0,
)

@Serializable
data class TableauDemain(
    val jour: String,
    @SerialName("intervenants_absents") val intervenantsAbsents: List<AbsentDemain> = emptyList(),
    @SerialName("seances_non_assurees") val seancesNonAssurees: List<SeanceNonAssureeDemain> = emptyList(),
    @SerialName("remplacements_faits") val remplacementsFaits: Long = 0,
    @SerialName("remplacements_a_faire") val remplacementsAFaire: Long = 0,
    @SerialName("salles_fermees") val sallesFermees: List<SalleFermeeDemain> = emptyList(),
    val changements: ChangementsDemain = ChangementsDemain(),
    val permanences: List<PermanenceDemain> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object EdtMobile {
    val MODULE_DEMAIN = Module("EDT_DEMAIN", "Demain", 81, "calendrier")

    const val DROIT_DEMAIN = "edt.demain_lire"

    val DECLARATION_DEMAIN: DeclarationModule =
        declarer(MODULE_DEMAIN) { c -> c.profil == Profil.PERSONNEL && c.a(DROIT_DEMAIN) }

    // ----- Semaine -----

    /** Lundi de la semaine de `jour`, décalé de `decalage` semaines. */
    fun lundi(jour: LocalDate, decalage: Int = 0): LocalDate =
        jour.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).plusWeeks(decalage.toLong())

    /** Sans `eleveId` : sa propre semaine (cible par défaut du serveur). */
    fun cheminSemaine(jour: String, eleveId: String? = null): String =
        "/edt/semaine?" + (eleveId?.let { "cible=eleve&id=${ApiClient.seg(it)}&" } ?: "") + "jour=${ApiClient.q(jour)}"

    /** Jours à afficher : ceux qui ont des cours ou sont fermés, dans l'ordre. */
    fun jours(s: SemaineEdt): List<String> =
        (s.seances.map { it.jour } + (s.joursFermes.map { it.jour } + s.joursStage + s.joursAccueil.map { it.jour }).filter { it >= s.lundi && it <= finDeSemaine(s.lundi) })
            .distinct().sorted()

    private fun finDeSemaine(lundi: String): String = try {
        LocalDate.parse(lundi).plusDays(6).toString()
    } catch (e: Exception) {
        lundi
    }

    fun seancesDu(s: SemaineEdt, jour: String): List<SeanceSemaine> =
        s.seances.filter { it.jour == jour }.sortedBy { it.heureDebut }

    /** La séance ne se tient pas à cette place. */
    fun sansCours(s: SeanceSemaine) = s.statut == "annulee" || s.statut == "deplacee"

    /**
     * Ce qui a changé, ou `null`. `moi` : compte connecté. `changements` : ceux de l'élève, seule source d'un changement
     * de salle (la semaine donne la nouvelle salle sans la signaler).
     */
    fun changement(s: SeanceSemaine, moi: String, changements: List<ChangementEdt> = emptyList()): String? {
        val salle = changements.firstOrNull { it.nature == "changement_salle" && it.creneauId == s.creneauId && it.jour == s.jour }
        val base = when (s.statut) {
            "annulee" -> "Annulé"
            "deplacee" -> "Déplacé" + (s.deplaceVers?.let { " au ${AgendaMobile.titreJour(it)}" } ?: "")
            "ajoutee" -> s.deplaceDepuis?.let { "Déplacé depuis le ${AgendaMobile.titreJour(it)}" } ?: "Cours ajouté"
            "remplacee" ->
                if (s.remplacantUserId == moi) "Vous remplacez" + (s.profNom?.let { " $it" } ?: "")
                else "Remplacé" + (s.remplacantNom?.let { " par $it" } ?: "")
            else -> salle?.let { "Salle changée" + (it.nouvelleSalle?.let { n -> " : $n" } ?: "") }
        }
        return listOfNotNull(base, s.remplacementEtat).joinToString(" · ").ifEmpty { null }
    }

    fun titreSeance(s: SeanceSemaine) = "${s.heureDebut.take(5)}–${s.heureFin.take(5)} · ${s.matiereLibelle}"

    /** `personnel` : on montre la classe ; élève et famille : le professeur. */
    fun detailSeance(s: SeanceSemaine, personnel: Boolean): String = listOfNotNull(
        (if (personnel) s.classe else s.profNom)?.takeIf { it.isNotBlank() },
        s.salle?.takeIf { it.isNotBlank() }?.let { "salle $it" },
    ).joinToString(" · ")

    // ----- Demain -----

    fun raisonNonAssuree(code: String) = if (code == "cours_vacant") "Poste vacant" else "Non assurée"

    fun resumeChangements(c: ChangementsDemain): String = listOf(
        c.annulees to "annulée(s)", c.deplacees to "déplacée(s)", c.neutralisees to "neutralisée(s)",
        c.modifiees to "modifiée(s)", c.ajoutees to "ajoutée(s)",
    ).filter { it.first > 0 }.joinToString(", ") { "${it.first} ${it.second}" }.ifBlank { "Aucun changement" }
}

// ---------- Appels ----------

suspend fun ApiClient.edtDemain(): TableauDemain = get("/edt/demain", TableauDemain.serializer())
