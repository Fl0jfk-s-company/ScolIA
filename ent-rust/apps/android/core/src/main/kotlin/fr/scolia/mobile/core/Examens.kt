package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Examens, côté famille (socle 38 : convocations EX6, certifications EX14, cérémonie EX15) ----------
// Sources : `ent-db/src/examens_ex6.rs` (`Convocation`, `GET /examens/mes-convocations`), `examens_ex14.rs` (`MonPassage`,
// `GET /examens/eleves/{id}/certifications`), `examens_ex15.rs` (`MonInvitation`, `GET /examens/eleves/{id}/invitations`).
// **Lecture seule** : l'accord de publication, l'opposition au droit à l'image et la réponse de présence engagent la
// famille et se font sur le web (D-003). Le serveur juge qui peut lire (un tiers reçoit « introuvable »). Aucune lecture ne
// passe par le cache hors ligne (résultats d'un élève, aménagements prévus). Résultats (EX13) : seuls les résultats **publiés** à la date nationale
// (R-EX25) arrivent ici, le serveur filtre ; rien n'est calculé ni déduit côté appli..

/** Une convocation (`GET /examens/mes-convocations`) : jour, heure, salle, table, matériel, aménagements prévus. */
@Serializable
data class ConvocationExamen(
    @SerialName("eleve_id") val eleveId: String,
    val libelle: String,
    /** Instant UTC (ISO 8601). */
    val debut: String,
    @SerialName("duree_minutes") val dureeMinutes: Int,
    val salle: String = "",
    @SerialName("numero_table") val numeroTable: Int = 0,
    val materiel: String? = null,
    /** R-EX17 : l'épreuve a changé depuis sa première publication. */
    val modifiee: Boolean = false,
    val mesures: List<String> = emptyList(),
)

/** Une épreuve d'un calendrier publié (`GET /examens/mes-epreuves`) : connue avant la salle. */
@Serializable
data class EpreuveCalendrierExamen(
    @SerialName("eleve_id") val eleveId: String? = null,
    val session: String,
    val libelle: String,
    /** Instant UTC (ISO 8601). */
    val debut: String,
    @SerialName("duree_minutes") val dureeMinutes: Int,
    val materiel: String? = null,
)

/** Un passage de certification non annulé (`GET /examens/eleves/{id}/certifications`). */
@Serializable
data class PassageCertification(
    @SerialName("passage_id") val passageId: String,
    @SerialName("eleve_id") val eleveId: String,
    val certification: String,
    @SerialName("passe_le") val passeLe: String,
    val resultat: String,
    val niveau: String? = null,
    @SerialName("attestation_id") val attestationId: String? = null,
    @SerialName("attestation_le") val attestationLe: String? = null,
)

/** Une invitation à la cérémonie de remise (`GET /examens/eleves/{id}/invitations`). */
@Serializable
data class InvitationCeremonie(
    @SerialName("ceremonie_id") val ceremonieId: String,
    val titre: String,
    val lieu: String? = null,
    @SerialName("a_lieu_le") val aLieuLe: String,
    val etat: String,
    val presence: String = "attendue",
    @SerialName("accord_responsable") val accordResponsable: Boolean = false,
    val opposition: Boolean = false,
    val majeur: Boolean = false,
)

/** Un passage d'oral à venir ou de la veille (`GET /examens/oral/mes-passages`, EX10) ; ne porte pas l'élève : le serveur ne renvoie que ceux de la famille. */
@Serializable
data class PassageOral(
    @SerialName("epreuve_id") val epreuveId: String,
    @SerialName("candidat_id") val candidatId: String,
    val jury: String,
    val debut: String,
    val fin: String,
    @SerialName("salle_epreuve_id") val salleEpreuveId: String? = null,
    val etat: String = "planifie",
)

/** Un résultat officiel **publié** (`GET /examens/mes-resultats`, EX13) : décision, mention et moyenne si communiquée. */
@Serializable
data class ResultatExamen(
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("examen_code") val examenCode: String,
    @SerialName("session_libelle") val sessionLibelle: String,
    val decision: String,
    val mention: String? = null,
    val moyenne: Double? = null,
    /** Date nationale de résultat (AAAA-MM-JJ). */
    @SerialName("date_resultat") val dateResultat: String,
)

/** Une inscription à un examen national (`GET /examens/mes-inscriptions`, EX12). La signature se fait sur le web. */
@Serializable
data class InscriptionExamen(
    @SerialName("inscription_id") val inscriptionId: String,
    @SerialName("eleve_id") val eleveId: String,
    val examen: String,
    val serie: String? = null,
    val etat: String,
    val options: List<String> = emptyList(),
    @SerialName("deja_signee_par_moi") val dejaSigneeParMoi: Boolean = false,
    val signee: Boolean = false,
    @SerialName("peut_signer") val peutSigner: Boolean = false,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object Examens {
    /** Aucune lecture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/examens/"

    const val MENTION_WEB = "L'accord de publication, l'opposition au droit à l'image et la réponse à l'invitation se font sur le web."

    const val MENTION_ORAUX = "Les passages d'oral concernent tous vos enfants ; le serveur n'indique pas lequel. Aucune note n'est affichée ici."

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm").withZone(PARIS)

    /** Instant UTC → « 18/06/2026 à 09:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible. */
    fun dateHeure(iso: String): String = runCatching { FORMAT.format(Instant.parse(iso)) }.getOrDefault(iso)

    /** « 1 h 30 », « 2 h », « 45 min ». */
    fun duree(minutes: Int): String = when {
        minutes < 60 -> "$minutes min"
        minutes % 60 == 0 -> "${minutes / 60} h"
        else -> "${minutes / 60} h ${"%02d".format(minutes % 60)}"
    }

    /** Convocations de l'enfant, dans l'ordre chronologique (ordre stable à égalité). */
    fun convocationsDe(eleveId: String, l: List<ConvocationExamen>): List<ConvocationExamen> =
        l.filter { it.eleveId == eleveId }.sortedBy { runCatching { Instant.parse(it.debut) }.getOrDefault(Instant.EPOCH) }

    /** Épreuves du calendrier de l'enfant, dans l'ordre chronologique. */
    fun calendrierDe(eleveId: String, l: List<EpreuveCalendrierExamen>): List<EpreuveCalendrierExamen> =
        l.filter { it.eleveId == eleveId }.sortedBy { runCatching { Instant.parse(it.debut) }.getOrDefault(Instant.EPOCH) }

    fun detailEpreuve(e: EpreuveCalendrierExamen): String {
        val base = "${dateHeure(e.debut)} · ${duree(e.dureeMinutes)} · ${e.session}"
        return e.materiel?.takeIf { it.isNotBlank() }?.let { "$base · Matériel : $it" } ?: base
    }

    fun detailConvocation(c: ConvocationExamen): String {
        val salle = if (c.salle.isBlank()) "Salle à venir" else "Salle ${c.salle}" + if (c.numeroTable > 0) ", table ${c.numeroTable}" else ""
        return "${dateHeure(c.debut)} · ${duree(c.dureeMinutes)} · $salle"
    }

    /** Matériel, aménagements prévus et mention « modifiée », en lignes courtes. */
    fun complementsConvocation(c: ConvocationExamen): List<String> = buildList {
        if (c.modifiee) add("Modifiée depuis la première publication")
        c.materiel?.takeIf { it.isNotBlank() }?.let { add("Matériel : $it") }
        if (c.mesures.isNotEmpty()) add("Aménagements prévus : ${c.mesures.joinToString(", ")}")
    }

    /** Passages d'oral dans l'ordre chronologique (ordre stable à égalité). */
    fun ordonnerPassagesOraux(l: List<PassageOral>): List<PassageOral> =
        l.sortedBy { runCatching { Instant.parse(it.debut) }.getOrDefault(Instant.EPOCH) }

    fun detailPassageOral(p: PassageOral): String {
        val fin = runCatching { dateHeure(p.fin).substringAfter(" à ") }.getOrDefault("")
        val creneau = if (fin.isBlank()) dateHeure(p.debut) else "${dateHeure(p.debut)} – $fin"
        return "$creneau · ${p.jury}"
    }

    fun libelleEtatPassageOral(e: String) = when (e) {
        "passe" -> "Passé"
        "absent" -> "Absent"
        else -> "Planifié"
    }

    fun libelleResultat(r: String) = when (r) {
        "reussi" -> "Réussi"
        "echoue" -> "Non réussi"
        "absent" -> "Absent"
        else -> r
    }

    /** Passages du plus récent au plus ancien. */
    fun ordonnerPassages(l: List<PassageCertification>): List<PassageCertification> = l.sortedByDescending { it.passeLe }

    fun detailPassage(p: PassageCertification): String {
        val date = "Passé le ${p.passeLe.take(10).split('-').reversed().joinToString("/")}"
        val parts = listOfNotNull(date, p.niveau?.takeIf { it.isNotBlank() }?.let { "niveau $it" }, if (p.attestationLe != null) "attestation disponible" else null)
        return parts.joinToString(" · ")
    }

    fun libelleDecision(d: String) = when (d) {
        "admis" -> "Admis"
        "ajourne" -> "Ajourné"
        "second_groupe" -> "Second groupe"
        "admis_apres_second_groupe" -> "Admis après le second groupe"
        "absent" -> "Absent"
        else -> d
    }

    fun libelleMention(m: String) = when (m) {
        "assez_bien" -> "Mention assez bien"
        "bien" -> "Mention bien"
        "tres_bien" -> "Mention très bien"
        "felicitations" -> "Mention très bien avec les félicitations du jury"
        else -> m
    }

    /** Résultats de l'enfant, du plus récent au plus ancien (ordre stable à égalité). */
    fun resultatsDe(eleveId: String, l: List<ResultatExamen>): List<ResultatExamen> =
        l.filter { it.eleveId == eleveId }.sortedByDescending { it.dateResultat }

    fun titreResultat(r: ResultatExamen) = "${r.examenCode} · ${r.sessionLibelle}"

    /** « Résultat du 05/07/2026 · Mention bien · moyenne 14,25 » ; la moyenne n'est montrée que si elle est communiquée. */
    fun detailResultat(r: ResultatExamen): String {
        val date = "Résultat du ${r.dateResultat.take(10).split('-').reversed().joinToString("/")}"
        val parts = listOfNotNull(
            date,
            r.mention?.takeIf { it.isNotBlank() }?.let { libelleMention(it) },
            r.moyenne?.let { "moyenne " + "%.2f".format(java.util.Locale.FRANCE, it) },
        )
        return parts.joinToString(" · ")
    }

    fun libelleExamen(code: String) = when (code) {
        "dnb" -> "Diplôme national du brevet"
        "bac_general" -> "Baccalauréat général"
        "bac_techno" -> "Baccalauréat technologique"
        "bac_pro" -> "Baccalauréat professionnel"
        "eam" -> "Épreuve anticipée de mathématiques"
        "cap" -> "CAP"
        else -> "Autre examen"
    }

    /** Ce qu'il reste à faire, en une ligne. */
    fun etatInscription(i: InscriptionExamen): String = when {
        i.peutSigner -> "À signer sur le web"
        i.etat == "confirmee" && i.signee -> "Confirmation signée"
        i.etat == "confirmee" && i.dejaSigneeParMoi -> "Vous avez signé, une autre signature manque"
        i.etat == "confirmee" -> "Signature attendue"
        i.etat == "deposee" -> "Dépôt déclaré par l'établissement"
        else -> "En préparation au secrétariat"
    }

    fun inscriptionsDe(eleveId: String, l: List<InscriptionExamen>): List<InscriptionExamen> = l.filter { it.eleveId == eleveId }

    fun libelleEtatCeremonie(e: String) = when (e) {
        "convoquee" -> "Convocations envoyées"
        "tenue" -> "Tenue"
        "annulee" -> "Annulée"
        else -> "En préparation"
    }

    fun libellePresence(p: String) = when (p) {
        "confirmee" -> "Présence confirmée"
        "declinee" -> "Ne viendra pas"
        else -> "Réponse attendue"
    }

    /** Invitations à venir d'abord (par date croissante), puis les cérémonies passées ou annulées. */
    fun ordonnerInvitations(l: List<InvitationCeremonie>): List<InvitationCeremonie> =
        l.sortedWith(compareBy<InvitationCeremonie> { it.etat == "tenue" || it.etat == "annulee" }.thenBy { it.aLieuLe })

    fun detailInvitation(i: InvitationCeremonie): String {
        val lieu = i.lieu?.takeIf { it.isNotBlank() }?.let { " · $it" }.orEmpty()
        return "${dateHeure(i.aLieuLe)}$lieu · ${libelleEtatCeremonie(i.etat)}"
    }

    /** Ce que la famille a décidé, en lignes courtes (l'accord ne concerne que les mineurs). */
    fun decisionsInvitation(i: InvitationCeremonie): List<String> = buildList {
        add(libellePresence(i.presence))
        if (!i.majeur) add(if (i.accordResponsable) "Accord de publication donné" else "Accord de publication non donné")
        add(if (i.opposition) "Opposition au droit à l'image déposée" else "Aucune opposition déposée")
    }
}

// ---------- Appels ----------

/** `GET /examens/mes-epreuves` : les épreuves des calendriers publiés. */
suspend fun ApiClient.mesEpreuvesExamens(): List<EpreuveCalendrierExamen> =
    get("/examens/mes-epreuves", ListSerializer(EpreuveCalendrierExamen.serializer()))

/** `GET /examens/mes-convocations` : les convocations de l'élève ou de tous les enfants du responsable. */
suspend fun ApiClient.mesConvocationsExamens(): List<ConvocationExamen> =
    get("/examens/mes-convocations", ListSerializer(ConvocationExamen.serializer()))

/** `GET /examens/oral/mes-passages` : les passages d'oral de l'élève ou de tous ses enfants (aucune note, aucune question tirée). */
suspend fun ApiClient.mesPassagesOraux(): List<PassageOral> =
    get("/examens/oral/mes-passages", ListSerializer(PassageOral.serializer()))

/** `GET /examens/mes-resultats` : les résultats publiés de l'élève ou de tous les enfants du responsable (le serveur filtre). */
suspend fun ApiClient.mesResultatsExamens(): List<ResultatExamen> =
    get("/examens/mes-resultats", ListSerializer(ResultatExamen.serializer()))

/** `GET /examens/mes-inscriptions` : les inscriptions de l'élève ou des enfants mineurs du responsable. */
suspend fun ApiClient.mesInscriptionsExamens(): List<InscriptionExamen> =
    get("/examens/mes-inscriptions", ListSerializer(InscriptionExamen.serializer()))

suspend fun ApiClient.certificationsEleve(eleveId: String): List<PassageCertification> =
    get("/examens/eleves/${ApiClient.seg(eleveId)}/certifications", ListSerializer(PassageCertification.serializer()))

suspend fun ApiClient.invitationsEleve(eleveId: String): List<InvitationCeremonie> =
    get("/examens/eleves/${ApiClient.seg(eleveId)}/invitations", ListSerializer(InvitationCeremonie.serializer()))

// ---------- Module (registre) ----------

/** Examens (socle 38) : convocations, résultats publiés, certifications, cérémonie de remise ; lecture, pour la famille et l'élève. */
val MODULE_EXAMENS = Module("EXAMENS", "Examens", 207, "examens")

val DECLARATION_EXAMENS = declarer(MODULE_EXAMENS) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }
