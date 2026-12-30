package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Suivi, côté personnel (socle 36, lot SO10 mobile ; SOC-141, SOC-146, SOC-150, SOC-156) ----------
// Sources : `ent-db/src/suivi_so3.rs` (`LignePreoccupation`, `DetailPreoccupation`), `ent-db/src/suivi_so4.rs` (`LigneDemande`,
// `DetailDemande`, `RdvAgenda`), `ent-api/src/suivi_so3.rs` et `suivi_so4.rs`. Version « quotidienne » : signaler une
// préoccupation sur un élève (tout le personnel), traiter la file des demandes et des préoccupations qui vous sont adressées,
// tenir son agenda de rendez-vous. Le serveur reste seul juge (R-SOC11) : il refuse ce que le droit ou le cercle ne permet pas.
// **Aucune notification** (R-SOC6). Seul le brouillon d'un signalement non envoyé est gardé, chiffré, effacé à l'envoi ou
// après 24 h (SOC-303) ; aucun texte reçu n'est mis en cache. La cellule peut valider une information préoccupante avec une
// session passkey (le serveur le contrôle), sans copie locale. Reste sur le web : rédaction de l'IP, veille, fonds social.

/** Un dossier de protection (statut seulement, jamais les suites). */
@Serializable
data class DossierIp(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val nature: String,
    val etat: String,
    val versions: Long = 0,
    @SerialName("derniere_validee") val derniereValidee: Boolean = false,
)

@Serializable
data class VersionIpMobile(val numero: Int, val texte: String, val complement: Boolean = false, val validee: Boolean = false)

@Serializable
data class CaptureBody(val nom: String, @SerialName("contenu_base64") val contenuBase64: String)

/** Une demande « parler à quelqu'un » dans la file d'un destinataire (sans le message). */
@Serializable
data class LigneDemande(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("type_actuel") val typeActuel: String,
    @SerialName("pour_camarade") val pourCamarade: Boolean = false,
    val le: String,
    @SerialName("prise_le") val priseLe: String? = null,
    @SerialName("cloturee_le") val clotureeLe: String? = null,
)

/** Une demande ouverte par son destinataire (lecture tracée côté serveur). */
@Serializable
data class DetailDemande(
    val ligne: LigneDemande,
    val message: String? = null,
    val reponses: List<ReponseDemande> = emptyList(),
)

/** Un rendez-vous de l'agenda du professionnel. */
@Serializable
data class RdvAgenda(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    @SerialName("demande_id") val demandeId: String? = null,
    val debut: String,
    val fin: String,
    val etat: String,
)

/** Une préoccupation dans la file de son destinataire (sans le texte). */
@Serializable
data class LignePreoccupation(
    val id: String,
    @SerialName("eleve_id") val eleveId: String,
    val origine: String,
    @SerialName("destinataire_cercle") val destinataireCercle: String,
    @SerialName("danger_immediat") val dangerImmediat: Boolean = false,
    val le: String,
    @SerialName("prise_le") val priseLe: String? = null,
    @SerialName("orientation_code") val orientationCode: String? = null,
    val escalade: String? = null,
)

@Serializable
data class DetailPreoccupation(
    val ligne: LignePreoccupation,
    val texte: String,
    val complements: List<String> = emptyList(),
    @SerialName("regroupee_avec") val regroupeeAvec: List<String> = emptyList(),
    @SerialName("dossier_id") val dossierId: String? = null,
)

/** Corps de `POST /suivi/preoccupations`. */
@Serializable
data class SignalementBody(
    @SerialName("eleve_id") val eleveId: String,
    val origine: String,
    @SerialName("destinataire_cercle") val destinataireCercle: String,
    @SerialName("danger_immediat") val dangerImmediat: Boolean,
    val texte: String,
)

@Serializable
data class ReponseProBody(val texte: String)

@Serializable
data class OrientationBody(val orientation: String, @SerialName("motif_code") val motifCode: String? = null)

@Serializable
data class Orientee(@SerialName("dossier_id") val dossierId: String? = null)

@Serializable
data class EtatRdvBody(val etat: String)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object SuiviPersonnel {
    const val TEXTE_MAX = 20_000
    const val REPONSE_MAX = 5_000

    /** Rappel affiché avant le formulaire : on décrit des faits, on ne diagnostique pas ; le danger immédiat passe par le 15 ou le 17. */
    const val RAPPEL = "Décris ce que tu as vu ou entendu, sans interpréter. Seuls les destinataires choisis le liront. Si un élève est en danger maintenant, appelle le 15 ou le 17."

    val DESTINATAIRES: List<Pair<String, String>> = listOf(
        "protection" to "La cellule de protection",
        "psy" to "La psychologue",
        "social" to "L'assistant social",
    )

    fun libelleDestinataire(code: String) = DESTINATAIRES.firstOrNull { it.first == code }?.second ?: "Destinataire inconnu"

    val ORIGINES: List<Pair<String, String>> = listOf(
        "direct" to "Constaté ou confié directement",
        "appel" to "Pendant l'appel",
        "message" to "Dans un message",
        "main_courante" to "Main courante",
        "discipline" to "Discipline",
        "infirmerie" to "Infirmerie",
        "inclusion" to "Inclusion",
        "internat" to "Internat",
    )

    fun libelleOrigine(code: String) = ORIGINES.firstOrNull { it.first == code }?.second ?: code

    /** Orientations possibles pour celui qui traite (R-SOC4 : un code, jamais de texte clinique). */
    val ORIENTATIONS: List<Pair<String, String>> = listOf(
        "ip" to "Information préoccupante",
        "signalement" to "Signalement",
        "psy" to "Psychologue",
        "social" to "Assistant social",
        "veille" to "Cellule de veille",
        "sans_suite" to "Sans suite",
    )

    fun libelleOrientation(code: String) = ORIENTATIONS.firstOrNull { it.first == code }?.second ?: code

    val MOTIFS_SANS_SUITE: List<Pair<String, String>> = listOf(
        "sans_objet" to "Sans objet",
        "deja_connu" to "Déjà connu",
        "complement_demande" to "Complément demandé",
        "traite_ailleurs" to "Traité ailleurs",
        "autre" to "Autre",
    )

    val ETATS_RDV: List<Pair<String, String>> = listOf("tenu" to "Tenu", "absent" to "Absent", "annule" to "Annulé")

    private fun libelleDestinataireDemande(code: String) = when (code) {
        "psy" -> "Psychologue"
        "social" -> "Assistant social"
        "infirmerie" -> "Infirmerie"
        "cpe" -> "Vie scolaire"
        "adulte_confiance" -> "Adulte de confiance"
        else -> code
    }

    /** Un signalement exige un élève et un texte ; le texte n'est jamais vide ni trop long. */
    fun erreurSignalement(eleveChoisi: Boolean, texte: String): String? = when {
        !eleveChoisi -> "Choisis l'élève concerné."
        texte.trim().isEmpty() -> "Décris ce qui t'inquiète."
        texte.trim().length > TEXTE_MAX -> "Le texte est trop long."
        else -> null
    }

    fun corpsSignalement(eleveId: String, origine: String, cercle: String, danger: Boolean, texte: String) =
        SignalementBody(eleveId, origine, cercle, danger, texte.trim())

    /** Clé d'idempotence : le même signalement rejoué après une coupure ne crée pas de doublon. */
    fun intention(c: SignalementBody) = "suivi-signalement:${c.eleveId}:${c.destinataireCercle}:${c.dangerImmediat}:${c.texte}"

    fun erreurReponse(texte: String): String? = when {
        texte.trim().isEmpty() -> "Écris ta réponse."
        texte.trim().length > REPONSE_MAX -> "La réponse est trop longue."
        else -> null
    }

    /** « Sans suite » exige un motif codé ; les autres orientations n'en portent pas. */
    fun corpsOrientation(orientation: String, motif: String?) =
        OrientationBody(orientation, if (orientation == "sans_suite") motif else null)

    fun erreurOrientation(orientation: String, motif: String?): String? =
        if (orientation == "sans_suite" && motif == null) "Choisis un motif." else null

    fun dateHeure(iso: String) = ParlerQuelquun.dateHeure(iso)

    fun statutDemande(d: LigneDemande): String = when {
        d.clotureeLe != null -> "Terminée"
        d.priseLe != null -> "Prise le ${dateHeure(d.priseLe)}"
        else -> "À prendre"
    }

    fun titreDemande(d: LigneDemande) =
        libelleDestinataireDemande(d.typeActuel) + if (d.pourCamarade) " · pour un camarade" else ""

    /** Les demandes à prendre d'abord, puis les plus anciennes devant (elles attendent depuis plus longtemps). */
    fun ordonnerDemandes(l: List<LigneDemande>): List<LigneDemande> =
        l.sortedWith(compareBy<LigneDemande> { it.clotureeLe != null }.thenBy { it.priseLe != null }.thenBy { it.le })

    fun statutPreoccupation(p: LignePreoccupation): String = when {
        p.orientationCode != null -> "Orientée : ${libelleOrientation(p.orientationCode)}"
        p.priseLe != null -> "Prise le ${dateHeure(p.priseLe)}"
        p.escalade == "chef" -> "Non prise : remontée au chef d'établissement"
        p.escalade == "delegue" -> "Non prise : remontée au délégué"
        else -> "À prendre"
    }

    fun titrePreoccupation(p: LignePreoccupation) =
        (if (p.dangerImmediat) "DANGER IMMÉDIAT · " else "") + libelleOrigine(p.origine) + " · " + libelleDestinataire(p.destinataireCercle)

    /** Le danger immédiat passe devant, puis les non prises, puis les plus anciennes. */
    fun ordonnerPreoccupations(l: List<LignePreoccupation>): List<LignePreoccupation> =
        l.sortedWith(compareBy<LignePreoccupation> { !it.dangerImmediat }.thenBy { it.orientationCode != null }.thenBy { it.priseLe != null }.thenBy { it.le })

    fun libelleRdv(r: RdvAgenda): String {
        val etat = when (r.etat) {
            "propose" -> "proposé, en attente de l'élève"
            "confirme" -> "confirmé"
            "tenu" -> "tenu"
            "absent" -> "absent"
            "annule" -> "annulé"
            else -> r.etat
        }
        return "${dateHeure(r.debut)} : $etat"
    }

    /** Seul un rendez-vous confirmé se clôt (tenu, absent) ; un rendez-vous proposé ou confirmé peut être annulé. */
    fun etatsPossibles(r: RdvAgenda): List<Pair<String, String>> = when (r.etat) {
        "confirme" -> ETATS_RDV
        "propose" -> ETATS_RDV.filter { it.first == "annule" }
        else -> emptyList()
    }

    const val DROIT_VALIDER_IP = "suivi.ip.valider"
    const val MESSAGE_VALIDATION_PASSKEY = "La validation exige une session ouverte avec votre passkey : reconnectez-vous avec elle."

    /** Le billet de sortie neutre ne s'émet que pour un rendez-vous confirmé (SOC-155). */
    fun billetPossible(r: RdvAgenda) = r.etat == "confirme"

    /** Les dossiers dont la dernière version attend une validation. */
    fun aValider(l: List<DossierIp>) = l.filter { it.etat != "close" && it.versions > 0 && !it.derniereValidee }

    fun libelleNatureIp(code: String) = if (code == "signalement") "Signalement" else "Information préoccupante"

    fun cleBrouillon(userId: String) = "brouillon-preoccupation:$userId"

    /** Agenda : les prochains rendez-vous d'abord. */
    fun ordonnerAgenda(l: List<RdvAgenda>) = l.sortedBy { it.debut }
}

// ---------- Appels ----------

suspend fun ApiClient.signalerPreoccupation(corps: SignalementBody, cle: String? = null): CreeSuivi =
    post("/suivi/preoccupations", json.encodeToString(SignalementBody.serializer(), corps), CreeSuivi.serializer(), cle = cle)

suspend fun ApiClient.demandesAtraiter(ouvertes: Boolean = true): List<LigneDemande> =
    get("/suivi/demandes/file?ouvertes=$ouvertes", ListSerializer(LigneDemande.serializer()))

suspend fun ApiClient.lireDemande(id: String): DetailDemande =
    get("/suivi/demandes/${ApiClient.seg(id)}", DetailDemande.serializer())

suspend fun ApiClient.prendreDemande(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/demandes/${ApiClient.seg(id)}/prise", null, cle)
}

suspend fun ApiClient.repondreDemande(id: String, texte: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/demandes/${ApiClient.seg(id)}/reponse", json.encodeToString(ReponseProBody.serializer(), ReponseProBody(texte)), cle)
}

suspend fun ApiClient.cloturerDemande(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/demandes/${ApiClient.seg(id)}/cloture", null, cle)
}

suspend fun ApiClient.agendaSuivi(): List<RdvAgenda> =
    get("/suivi/rdv/agenda", ListSerializer(RdvAgenda.serializer()))

suspend fun ApiClient.etatRdvSuivi(id: String, etat: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/rdv/${ApiClient.seg(id)}/etat", json.encodeToString(EtatRdvBody.serializer(), EtatRdvBody(etat)), cle)
}

suspend fun ApiClient.preoccupationsAtraiter(ouvertes: Boolean = true): List<LignePreoccupation> =
    get("/suivi/preoccupations/file?ouvertes=$ouvertes", ListSerializer(LignePreoccupation.serializer()))

suspend fun ApiClient.lirePreoccupation(id: String): DetailPreoccupation =
    get("/suivi/preoccupations/${ApiClient.seg(id)}", DetailPreoccupation.serializer())

suspend fun ApiClient.prendrePreoccupation(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/preoccupations/${ApiClient.seg(id)}/prise", null, cle)
}

suspend fun ApiClient.orienterPreoccupation(id: String, corps: OrientationBody, cle: String? = null): Orientee =
    post("/suivi/preoccupations/${ApiClient.seg(id)}/orientation", json.encodeToString(OrientationBody.serializer(), corps), Orientee.serializer(), cle = cle)

suspend fun ApiClient.billetSortie(rdvId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/rdv/${ApiClient.seg(rdvId)}/billet-sortie", null, cle)
}

suspend fun ApiClient.joindreCapture(preoccupationId: String, corps: CaptureBody, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/preoccupations/${ApiClient.seg(preoccupationId)}/captures", json.encodeToString(CaptureBody.serializer(), corps), cle)
}

suspend fun ApiClient.dossiersProtection(): List<DossierIp> =
    get("/suivi/protection/dossiers", ListSerializer(DossierIp.serializer()))

suspend fun ApiClient.versionsIp(dossierId: String): List<VersionIpMobile> =
    get("/suivi/protection/dossiers/${ApiClient.seg(dossierId)}/versions", ListSerializer(VersionIpMobile.serializer()))

suspend fun ApiClient.validerIp(dossierId: String, cle: String? = null) {
    envoyerSansReponse("POST", "/suivi/protection/dossiers/${ApiClient.seg(dossierId)}/validation", null, cle)
}

// ---------- Module (registre) ----------

/** « Suivi » (socle 36, SO10) : le personnel signale, traite ses files et tient son agenda de rendez-vous. */
val MODULE_SUIVI_PERSONNEL = Module("SUIVI_PERSONNEL", "Suivi des élèves", 232, "suivi")

val DECLARATION_SUIVI_PERSONNEL = declarer(MODULE_SUIVI_PERSONNEL) {
    it.profil == Profil.PERSONNEL && (
        it.a("suivi.preoccupation.signaler") || it.a("suivi.preoccupation.traiter") ||
            it.a("suivi.demande.traiter") || it.a("suivi.rdv.gerer") || it.a(SuiviPersonnel.DROIT_VALIDER_IP)
        )
}
