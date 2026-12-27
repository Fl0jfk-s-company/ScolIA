package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.TemporalAdjusters

// ---------- Emploi du temps (socle 10) : ma semaine, demain, demandes des professeurs ----------
// Sources : `ent-api/src/edt_s2.rs` (`/edt/semaine`), `ent-types/src/edt_t4.rs` (`/edt/demain`), `ent-api/src/edt_t13.rs`
// (`/edt/demandes`). Le serveur décide de tout : l'appli affiche et gère le 403.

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
)

@Serializable
data class JourFerme(val jour: String, val libelle: String = "")

@Serializable
data class SemaineEdt(
    val lundi: String,
    @SerialName("semaine_ab") val semaineAb: String? = null,
    @SerialName("jours_fermes") val joursFermes: List<JourFerme> = emptyList(),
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

@Serializable
data class EdtDemande(
    val id: String,
    /** `deplacement`, `echange`, `salle`, `rattrapage`. */
    val nature: String,
    @SerialName("demandeur_user_id") val demandeurUserId: String,
    @SerialName("nouveau_jour") val nouveauJour: String? = null,
    @SerialName("heure_debut") val heureDebut: String? = null,
    @SerialName("heure_fin") val heureFin: String? = null,
    @SerialName("collegue_user_id") val collegueUserId: String? = null,
    val raison: String? = null,
    /** `en_attente_collegue`, `en_attente_adjoint`, `acceptee`, `refusee`, `annulee`. */
    val etat: String,
    @SerialName("decision_motif") val decisionMotif: String? = null,
    val auto: Boolean = false,
    @SerialName("cree_le") val creeLe: String = "",
    /** Professeur et séance du demandeur, puis du collègue (échange), et salle voulue, en clair. */
    @SerialName("seance_texte") val seanceTexte: String? = null,
    @SerialName("contre_texte") val contreTexte: String? = null,
    @SerialName("salle_texte") val salleTexte: String? = null,
)

@Serializable
data class ConflitDemande(val code: String, val dur: Boolean = true, val nombre: Long = 0)

@Serializable
data class ResultatDemandeEdt(
    val demande: EdtDemande,
    val appliquee: Boolean = false,
    val conflits: List<ConflitDemande> = emptyList(),
)

@Serializable
data class ReponseEchangeBody(val accepte: Boolean)

@Serializable
data class DecisionDemandeBody(val accepte: Boolean, val motif: String? = null)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide. */
object EdtMobile {
    val MODULE_DEMAIN = Module("EDT_DEMAIN", "Demain", 81, "calendrier")
    val MODULE_DEMANDES = Module("EDT_DEMANDES", "Demandes d'emploi du temps", 82, "modifier")

    const val DROIT_DEMAIN = "edt.demain_lire"
    const val DROIT_FAIRE = "edt.demande_faire"
    const val DROIT_TRAITER = "edt.demande_traiter"
    const val MAX_MOTIF = 300

    val DECLARATION_DEMAIN: DeclarationModule =
        declarer(MODULE_DEMAIN) { c -> c.profil == Profil.PERSONNEL && c.a(DROIT_DEMAIN) }
    val DECLARATION_DEMANDES: DeclarationModule =
        declarer(MODULE_DEMANDES) { c -> c.profil == Profil.PERSONNEL && (c.a(DROIT_FAIRE) || c.a(DROIT_TRAITER)) }

    // ----- Semaine -----

    /** Lundi de la semaine de `jour`, décalé de `decalage` semaines. */
    fun lundi(jour: LocalDate, decalage: Int = 0): LocalDate =
        jour.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).plusWeeks(decalage.toLong())

    /** Sans `eleveId` : sa propre semaine (cible par défaut du serveur). */
    fun cheminSemaine(jour: String, eleveId: String? = null): String =
        "/edt/semaine?" + (eleveId?.let { "cible=eleve&id=${ApiClient.seg(it)}&" } ?: "") + "jour=${ApiClient.q(jour)}"

    /** Jours à afficher : ceux qui ont des cours ou sont fermés, dans l'ordre. */
    fun jours(s: SemaineEdt): List<String> =
        (s.seances.map { it.jour } + s.joursFermes.map { it.jour }.filter { it >= s.lundi && it <= finDeSemaine(s.lundi) })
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
        return when (s.statut) {
            "annulee" -> "Annulé"
            "deplacee" -> "Déplacé" + (s.deplaceVers?.let { " au ${AgendaMobile.titreJour(it)}" } ?: "")
            "ajoutee" -> s.deplaceDepuis?.let { "Déplacé depuis le ${AgendaMobile.titreJour(it)}" } ?: "Cours ajouté"
            "remplacee" ->
                if (s.remplacantUserId == moi) "Vous remplacez" + (s.profNom?.let { " $it" } ?: "")
                else "Remplacé" + (s.remplacantNom?.let { " par $it" } ?: "")
            else -> salle?.let { "Salle changée" + (it.nouvelleSalle?.let { n -> " : $n" } ?: "") }
        }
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

    // ----- Demandes -----

    fun nature(code: String) = when (code) {
        "deplacement" -> "Déplacement"
        "echange" -> "Échange de séances"
        "salle" -> "Changement de salle"
        "rattrapage" -> "Rattrapage"
        else -> code
    }

    fun etat(d: EdtDemande) = when (d.etat) {
        "en_attente_collegue" -> "Attend la réponse du collègue"
        "en_attente_adjoint" -> "Attend la décision"
        "acceptee" -> if (d.auto) "Acceptée automatiquement" else "Acceptée"
        "refusee" -> "Refusée"
        "annulee" -> "Annulée"
        else -> d.etat
    }

    fun aRepondre(d: EdtDemande, moi: String) = d.etat == "en_attente_collegue" && d.collegueUserId == moi

    fun annulable(d: EdtDemande, moi: String) =
        d.demandeurUserId == moi && (d.etat == "en_attente_collegue" || d.etat == "en_attente_adjoint")

    /** Nul ne décide sa propre demande (le serveur le refuse aussi). */
    fun decidable(d: EdtDemande, moi: String) = d.etat == "en_attente_adjoint" && d.demandeurUserId != moi

    /** Mes demandes, celles qui attendent ma réponse d'abord (ordre du serveur ensuite). */
    fun trier(l: List<EdtDemande>, moi: String) = l.sortedByDescending { aRepondre(it, moi) }

    fun origine(d: EdtDemande, moi: String) = if (d.demandeurUserId == moi) "Votre demande" else "Un collègue vous propose un échange"

    fun detail(d: EdtDemande): String = listOfNotNull(
        d.seanceTexte?.let { (if (d.nature == "echange") "Séance cédée : " else "Séance : ") + it },
        d.contreTexte?.let { "Contre : $it" },
        d.salleTexte?.let { "Salle demandée : $it" },
        d.nouveauJour?.let { "Pour le ${AgendaMobile.titreJour(it)}" },
        d.heureDebut?.let { debut -> debut.take(5) + (d.heureFin?.let { "–" + it.take(5) } ?: "") },
        d.raison?.takeIf { it.isNotBlank() },
        d.decisionMotif?.takeIf { it.isNotBlank() }?.let { "Motif : $it" },
    ).joinToString(" · ")

    /** Un refus exige un motif. */
    fun decisionValide(accepte: Boolean, motif: String) = motif.trim().length <= MAX_MOTIF && (accepte || motif.isNotBlank())

    /** Message après une décision : une acceptation bloquée par des conflits laisse la demande en attente. */
    fun messageDecision(r: ResultatDemandeEdt): String = when {
        r.conflits.isNotEmpty() ->
            "Rien n'a été appliqué : conflit d'emploi du temps (${r.conflits.joinToString(", ") { it.code }}). La demande reste en attente."
        r.appliquee -> "Demande acceptée et appliquée à l'emploi du temps."
        r.demande.etat == "refusee" -> "Demande refusée."
        else -> "Décision enregistrée."
    }
}

// ---------- Appels ----------

suspend fun ApiClient.edtDemain(): TableauDemain = get("/edt/demain", TableauDemain.serializer())

suspend fun ApiClient.demandesEdt(): List<EdtDemande> = get("/edt/demandes", ListSerializer(EdtDemande.serializer()))

suspend fun ApiClient.fileDemandesEdt(): List<EdtDemande> =
    get("/edt/demandes/file", ListSerializer(EdtDemande.serializer()))

suspend fun ApiClient.annulerDemandeEdt(id: String, cle: String? = null): EdtDemande =
    post("/edt/demandes/${ApiClient.seg(id)}/annuler", "{}", EdtDemande.serializer(), cle = cle)

suspend fun ApiClient.repondreEchangeEdt(id: String, accepte: Boolean, cle: String? = null): EdtDemande =
    post(
        "/edt/demandes/${ApiClient.seg(id)}/echange",
        json.encodeToString(ReponseEchangeBody.serializer(), ReponseEchangeBody(accepte)),
        EdtDemande.serializer(),
        cle = cle,
    )

suspend fun ApiClient.deciderDemandeEdt(id: String, accepte: Boolean, motif: String? = null, cle: String? = null): ResultatDemandeEdt =
    post(
        "/edt/demandes/${ApiClient.seg(id)}/decision",
        json.encodeToString(DecisionDemandeBody.serializer(), DecisionDemandeBody(accepte, motif?.trim()?.takeIf { it.isNotEmpty() })),
        ResultatDemandeEdt.serializer(),
        cle = cle,
    )
