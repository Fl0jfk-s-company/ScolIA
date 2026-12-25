package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.Instant
import java.time.OffsetDateTime

// ---------- Vie scolaire du jour (assiduité, socle 12, lots AS6 et AS14b-bis) ----------
// Sources : `ent-db/src/assiduite_as6.rs` (file du matin, alertes, « prévenir maintenant »),
// `assiduite_tableau.rs` (exclus du jour), routes `ent-api/src/assiduite_verification.rs` et `assiduite_tableau.rs`.
// Le serveur décide de tout (droits `appel.verifier`, `absences.lire`, `assiduite.alerter`, `assiduite.suivre`) : l'appli
// affiche, classe comme le serveur (champ `rang`) et ne déduit aucun droit. Ces données (absences, localisation d'un
// mineur, vigilance) ne passent jamais par le cache hors ligne.

/** Une ligne de la file du matin : une ligne par élève, ses autres raisons sont dans [raisons]. */
@Serializable
data class EntreeFile(
    val cle: String,
    /** `urgence`, `non_arrivee`, `apres_presence`, `non_jointe`, `sans_nouvelles`, `appel_non_fait`, `incoherence`. */
    val categorie: String,
    val raisons: List<String> = emptyList(),
    /** 1 (le plus urgent) à 9. */
    val niveau: Int = 9,
    val rang: Int = 0,
    @SerialName("eleve_id") val eleveId: String? = null,
    val nom: String? = null,
    val prenom: String? = null,
    val classe: String? = null,
    val mineur: Boolean? = null,
    /** Drapeau de vigilance, sans motif. */
    val vigilance: Boolean = false,
    /** Heure locale du premier constat, `HH:MM:SS`. */
    val depuis: String? = null,
    @SerialName("minutes_depuis") val minutesDepuis: Long? = null,
    @SerialName("nb_seances") val nbSeances: Long? = null,
    @SerialName("absence_id") val absenceId: String? = null,
    @SerialName("alerte_id") val alerteId: String? = null,
    @SerialName("creneau_id") val creneauId: String? = null,
    @SerialName("classe_seance") val classeSeance: String? = null,
    @SerialName("intervenant_user_id") val intervenantUserId: String? = null,
    @SerialName("detail_code") val detailCode: String? = null,
    @SerialName("contacts_joints") val contactsJoints: Long = 0,
    @SerialName("contacts_sans_succes") val contactsSansSucces: Long = 0,
    /** Verrou « je prends » encore valide. */
    @SerialName("pris_par") val prisPar: String? = null,
    @SerialName("pris_jusqua") val prisJusqua: String? = null,
)

/** `GET /assiduite/file-du-matin`. Les compteurs par catégorie sont recomptés depuis les entrées. */
@Serializable
data class FileDuMatin(
    val jour: String,
    @SerialName("heure_locale") val heureLocale: String,
    val entrees: List<EntreeFile> = emptyList(),
    /** Classes dont la personne est CPE référent ce jour-là ; vide : elle voit tout. */
    @SerialName("mes_classes") val mesClasses: List<String> = emptyList(),
)

/** `GET /assiduite/exclus-du-jour` : un élève exclu de cours dont l'arrivée à la vie scolaire n'est pas confirmée. */
@Serializable
data class ExcluDuJour(
    @SerialName("appel_id") val appelId: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    val classe: String? = null,
    val mineur: Boolean = true,
    val depuis: String,
    @SerialName("minutes_depuis") val minutesDepuis: Long = 0,
    /** Déjà dans le bandeau « Urgent » (dix minutes sans arrivée au moins). */
    val urgent: Boolean = false,
    @SerialName("creneau_id") val creneauId: String? = null,
)

@Serializable
data class ExclusDuJour(
    @SerialName("heure_locale") val heureLocale: String,
    val exclus: List<ExcluDuJour> = emptyList(),
)

/** Réponse de « je prends » et de « traiter ». */
@Serializable
data class AlerteAsd(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val kind: String,
    val jour: String,
    val statut: String,
    @SerialName("pris_par") val prisPar: String? = null,
    @SerialName("pris_jusqua") val prisJusqua: String? = null,
    @SerialName("cloture_code") val clotureCode: String? = null,
    @SerialName("cree_le") val creeLe: String,
)

@Serializable
data class ClotureAlerteBody(val code: String)

@Serializable
data class PrevenirBody(@SerialName("raison_code") val raisonCode: String)

/** Réponse de « prévenir maintenant » : rien n'est envoyé deux fois le même jour pour le même élève. */
@Serializable
data class ResultatPrevenir(
    val id: String,
    @SerialName("avis_id") val avisId: String,
    @SerialName("deja_fait") val dejaFait: Boolean = false,
    val destinataires: Long = 0,
    /** Aucun responsable joignable par le moteur : la vie scolaire appelle, la ligne reste dans la file. */
    @SerialName("sans_destinataire") val sansDestinataire: Boolean = false,
    @SerialName("avis_retire") val avisRetire: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur valide, classe et décide des droits. */
object VieScolaireJour {
    /** Chemins de ce lot : aucune lecture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/assiduite/"

    /** Issues qu'une personne peut donner à une alerte, dans l'ordre d'affichage (« corrigé » est réservé au système). */
    val CLOTURES = listOf("localise", "arrive", "famille_jointe", "famille_deja_informee", "sans_suite", "fausse_alerte")

    /** Raisons de « prévenir maintenant » (liste fermée du serveur), dans l'ordre d'affichage. */
    val RAISONS_PREVENIR = listOf(
        "fugue_suspectee",
        "eleve_en_danger",
        "absence_inexpliquee_grave",
        "demande_de_la_famille",
        "autre_urgence",
    )

    /** Catégories dans l'ordre de la file (du plus urgent au plus administratif). */
    val CATEGORIES = listOf("urgence", "non_arrivee", "apres_presence", "non_jointe", "sans_nouvelles", "appel_non_fait", "incoherence")

    /** Message après une erreur de transport : l'issue est incertaine, renvoyer rejoue la même clé (aucun doublon). */
    const val MESSAGE_COUPURE = "La connexion a échoué : le geste n'est peut-être pas passé. Actualisez la liste pour le vérifier, puis recommencez si besoin (il ne sera pas fait deux fois)."

    /** La file dans l'ordre du serveur (rang, puis niveau) ; une catégorie `null` ou vide garde tout. */
    private val URGENTES = setOf("urgence", "non_arrivee", "apres_presence")

    /** File bornée aux classes du CPE référent : l'urgent et les lignes sans classe restent toujours visibles. */
    fun perimetre(f: FileDuMatin, toutEtablissement: Boolean): FileDuMatin =
        if (toutEtablissement || f.mesClasses.isEmpty()) f
        else f.copy(entrees = f.entrees.filter {
            it.categorie in URGENTES || (it.classe ?: it.classeSeance).let { c -> c == null || c in f.mesClasses }
        })

    fun file(f: FileDuMatin, categorie: String? = null): List<EntreeFile> =
        f.entrees.filter { categorie == null || it.categorie == categorie }.sortedWith(compareBy({ it.rang }, { it.niveau }, { it.cle }))

    /** Nombre d'entrées par catégorie (onglets), recompté depuis les entrées. */
    fun compteurs(f: FileDuMatin): Map<String, Int> = f.entrees.groupingBy { it.categorie }.eachCount()

    fun libelleCategorie(c: String): String = when (c) {
        "urgence" -> "Urgences"
        "non_arrivee" -> "Exclus non arrivés"
        "apres_presence" -> "Absents après présence"
        "non_jointe" -> "Famille non jointe"
        "sans_nouvelles" -> "Sans nouvelles"
        "appel_non_fait" -> "Appels non faits"
        "incoherence" -> "Incohérences"
        else -> "Autre"
    }

    fun libelleRaison(r: String): String = when (r) {
        "urgence" -> "Prévenir maintenant demandé"
        "non_arrivee" -> "Exclu de cours, pas arrivé"
        "apres_presence" -> "Absent après avoir été présent"
        "non_jointe" -> "Famille non jointe"
        "sans_nouvelles" -> "Sans nouvelles"
        "appel_non_fait" -> "Appel non fait"
        "incoherence" -> "Incohérence entre deux appels"
        else -> r
    }

    fun nomEleve(e: EntreeFile): String =
        listOfNotNull(e.prenom?.takeIf { it.isNotBlank() }, e.nom?.takeIf { it.isNotBlank() }).joinToString(" ")
            .ifEmpty { if (e.categorie == "appel_non_fait" || e.categorie == "incoherence") "Appel" else "Élève" }

    /** `Depuis 8 h 05 (25 min)` ; sans heure connue, texte vide. */
    fun depuis(heure: String?, minutes: Long?): String {
        if (heure == null) return ""
        val h = Inclusion.heure(heure)
        return if (minutes != null && minutes >= 0) "Depuis $h ($minutes min)" else "Depuis $h"
    }

    /** Détail d'une ligne : classe, depuis quand, autres raisons, vigilance, contacts. Jamais de motif. */
    fun detail(e: EntreeFile): String {
        val parts = mutableListOf<String>()
        (e.classe ?: e.classeSeance)?.takeIf { it.isNotBlank() }?.let { parts += it }
        depuis(e.depuis, e.minutesDepuis).takeIf { it.isNotEmpty() }?.let { parts += it }
        e.nbSeances?.takeIf { it > 1 }?.let { parts += "$it séances" }
        if (e.mineur == true) parts += "mineur"
        if (e.vigilance) parts += "sous vigilance"
        if (e.contactsJoints + e.contactsSansSucces > 0) {
            parts += "contacts : ${e.contactsJoints} joint(s), ${e.contactsSansSucces} sans succès"
        }
        val autres = e.raisons.filter { it != e.categorie }.map(::libelleRaison)
        if (autres.isNotEmpty()) parts += "aussi : " + autres.joinToString(", ")
        return parts.joinToString(" · ")
    }

    /** Verrou « je prends » valide et tenu par un autre : vrai si [prisPar] est un collègue et [prisJusqua] est dans le futur. */
    fun prisParUnAutre(e: EntreeFile, monId: String, maintenant: Instant = Instant.now()): Boolean {
        val par = e.prisPar ?: return false
        if (par == monId) return false
        val jusqua = instant(e.prisJusqua) ?: return false
        return jusqua.isAfter(maintenant)
    }

    fun prisParMoi(e: EntreeFile, monId: String, maintenant: Instant = Instant.now()): Boolean {
        if (e.prisPar != monId) return false
        val jusqua = instant(e.prisJusqua) ?: return false
        return jusqua.isAfter(maintenant)
    }

    /** « Je prends » : une alerte existe et personne d'autre ne la tient. */
    fun peutPrendre(e: EntreeFile, monId: String, maintenant: Instant = Instant.now()): Boolean =
        e.alerteId != null && !prisParUnAutre(e, monId, maintenant) && !prisParMoi(e, monId, maintenant)

    /** « Clôturer » : une alerte existe et aucun collègue ne la tient (le serveur décide en dernier). */
    fun peutCloturer(e: EntreeFile, monId: String, maintenant: Instant = Instant.now()): Boolean =
        e.alerteId != null && !prisParUnAutre(e, monId, maintenant)

    /** « Prévenir la famille maintenant » : une ligne d'élève, hors appel non fait ou incohérence. */
    fun peutPrevenir(e: EntreeFile): Boolean = e.eleveId != null && e.categorie != "appel_non_fait" && e.categorie != "incoherence"

    fun libelleCloture(code: String): String = when (code) {
        "localise" -> "Élève localisé"
        "arrive" -> "Élève arrivé"
        "famille_jointe" -> "Famille jointe"
        "famille_deja_informee" -> "Famille déjà informée"
        "sans_suite" -> "Sans suite"
        "fausse_alerte" -> "Fausse alerte"
        "corrige" -> "Corrigé"
        else -> code
    }

    fun libelleRaisonPrevenir(code: String): String = when (code) {
        "fugue_suspectee" -> "Fugue suspectée"
        "eleve_en_danger" -> "Élève en danger"
        "absence_inexpliquee_grave" -> "Absence inexpliquée grave"
        "demande_de_la_famille" -> "Demande de la famille"
        "autre_urgence" -> "Autre urgence"
        else -> code
    }

    /** Résultat de « prévenir maintenant » en une phrase pour la personne qui l'a demandé. */
    fun messagePrevenir(r: ResultatPrevenir): String = when {
        r.dejaFait -> "Déjà fait aujourd'hui pour cet élève : rien n'a été renvoyé."
        r.sansDestinataire -> "Aucun responsable joignable par l'application : appelez la famille, la ligne reste dans la file."
        r.destinataires == 1L -> "La famille est prévenue (1 destinataire)."
        else -> "La famille est prévenue (${r.destinataires} destinataires)."
    }

    fun libelleExclu(x: ExcluDuJour): String = "${x.prenom} ${x.nom}".trim()

    fun detailExclu(x: ExcluDuJour): String {
        val parts = mutableListOf<String>()
        x.classe?.takeIf { it.isNotBlank() }?.let { parts += it }
        parts += "exclu à ${Inclusion.heure(x.depuis)} (${x.minutesDepuis} min)"
        if (x.mineur) parts += "mineur"
        if (x.urgent) parts += "urgent : toujours pas arrivé"
        return parts.joinToString(" · ")
    }

    // Intentions d'écriture (idempotence) : la même demande garde la même clé tant que l'issue est incertaine.
    fun intentionPrendre(alerteId: String) = "vs-prendre:$alerteId"
    fun intentionCloturer(alerteId: String, code: String) = "vs-cloturer:$alerteId:$code"
    fun intentionPrevenir(eleveId: String, raison: String) = "vs-prevenir:$eleveId:$raison"

    private fun instant(iso: String?): Instant? =
        if (iso == null) null else try {
            OffsetDateTime.parse(iso).toInstant()
        } catch (e: Exception) {
            null
        }
}

// ---------- Appels ----------

suspend fun ApiClient.fileDuMatin(jour: String? = null): FileDuMatin =
    get("/assiduite/file-du-matin" + (jour?.let { "?jour=${ApiClient.q(it)}" } ?: ""), FileDuMatin.serializer())

suspend fun ApiClient.exclusDuJour(): ExclusDuJour = get("/assiduite/exclus-du-jour", ExclusDuJour.serializer())

/** « Je prends » : verrou de quinze minutes ; réponse = l'alerte à jour. */
suspend fun ApiClient.prendreAlerte(alerteId: String, cle: String? = null): AlerteAsd =
    post("/assiduite/alertes/${ApiClient.seg(alerteId)}/prendre", "{}", AlerteAsd.serializer(), cle = cle)

suspend fun ApiClient.traiterAlerte(alerteId: String, code: String, cle: String? = null): AlerteAsd =
    post(
        "/assiduite/alertes/${ApiClient.seg(alerteId)}/traiter",
        json.encodeToString(ClotureAlerteBody.serializer(), ClotureAlerteBody(code)),
        AlerteAsd.serializer(),
        cle = cle,
    )

/** Envoie un avis à la famille tout de suite : **toujours après confirmation** de la personne. */
suspend fun ApiClient.prevenirMaintenant(eleveId: String, raisonCode: String, cle: String? = null): ResultatPrevenir =
    post(
        "/assiduite/eleves/${ApiClient.seg(eleveId)}/prevenir-maintenant",
        json.encodeToString(PrevenirBody.serializer(), PrevenirBody(raisonCode)),
        ResultatPrevenir.serializer(),
        cle = cle,
    )
