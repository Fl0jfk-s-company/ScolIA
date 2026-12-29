package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Assistant IA : l'assistant du personnel sur mobile (socle 30, lot CH9b) ----------
// Sources : `ent-types/src/ia.rs` (DTO) et `ent-api/src/ia.rs` (routes `/ia/*`, personnel seulement, droit `ia.utiliser`).
// Règles tenues : mention « assistant automatique » toujours affichée (art. 50 du règlement européen, R-CH19) ; texte du
// modèle rendu en texte, jamais en HTML (R-CH48) ; rien n'est gardé hors ligne ni dans le stockage de l'appareil (R-CH10) ;
// l'assistant ne confirme jamais lui-même : un brouillon est confirmé par la personne, sur sa carte, et le serveur re-vérifie.
// Le serveur décide de tout (droits, quota, coupe-circuit, tâches ouvertes) ; un refus se lit tel quel. Le réglage de
// l'assistant (`ia.parametrer`), le journal et les incidents restent sur le web (D-003). La dictée (CH9b, suite) viendra avec le socle 11.

@Serializable
data class TacheEtatIa(val code: String, @SerialName("avec_modele") val avecModele: Boolean = false, val ouverte: Boolean = false)

/** `GET /ia/etat`. */
@Serializable
data class EtatIa(
    val actif: Boolean = false,
    @SerialName("modele_branche") val modeleBranche: Boolean = false,
    val mention: String = "",
    @SerialName("conservation_jours") val conservationJours: Int = 0,
    val taches: List<TacheEtatIa> = emptyList(),
)

@Serializable
data class DemandeTacheIaBody(val texte: String)

/** `POST /ia/taches/{tache}`. `mode` : `avec_modele` ou `sans_modele`. */
@Serializable
data class ReponseTacheIa(val tache: String, val mode: String = "sans_modele", val texte: String = "", val mention: String = "")

/** `GET /ia/consommation` : mon quota du jour (compteurs seulement). */
@Serializable
data class ConsommationIa(
    @SerialName("appels_aujourdhui") val appelsAujourdhui: Long = 0,
    @SerialName("quota_jour") val quotaJour: Long = 0,
    @SerialName("quota_restant") val quotaRestant: Long = 0,
)

@Serializable
data class QuestionDocumentIaBody(val question: String)

@Serializable
data class SourceDocumentIa(val id: String, val titre: String, val extrait: String = "")

/** `POST /ia/documents/question` : sans source, aucune réponse inventée (`reponse` absente). */
@Serializable
data class ReponseDocumentIa(val reponse: String? = null, val sources: List<SourceDocumentIa> = emptyList(), val mention: String = "")

@Serializable
data class ConversationIa(
    val id: String,
    @SerialName("eleve_id") val eleveId: String? = null,
    val titre: String = "",
    @SerialName("cree_le") val creeLe: String = "",
    @SerialName("maj_le") val majLe: String = "",
    /** Date d'effacement automatique. */
    @SerialName("effacer_apres") val effacerApres: String = "",
)

@Serializable
data class MessageIa(val rang: Int = 0, val auteur: String = "personne", val contenu: String = "", @SerialName("cree_le") val creeLe: String = "")

/** `GET /ia/conversations/{id}` : relue en base par le serveur. */
@Serializable
data class ConversationCompleteIa(val conversation: ConversationIa, val messages: List<MessageIa> = emptyList(), val mention: String = "")

@Serializable
data class ElementBrouillonIa(val rang: Int, val apercu: String = "", val retenu: Boolean = true)

/** `GET /ia/brouillons/{id}` : aperçu **rédigé par le serveur**, jamais par le modèle. */
@Serializable
data class BrouillonIa(
    val id: String,
    @SerialName("commande_code") val commandeCode: String = "",
    val niveau: String = "",
    val etat: String = "",
    val apercu: String = "",
    @SerialName("expire_le") val expireLe: String = "",
    val elements: List<ElementBrouillonIa> = emptyList(),
    val mention: String = "",
)

/** `POST /ia/brouillons/{id}/confirmer` : `execute` ou `refuse_reverification` (avec le nouvel aperçu à relire). */
@Serializable
data class IssueConfirmationIa(val issue: String, @SerialName("nouvel_apercu") val nouvelApercu: String? = null)

@Serializable
data class RetenirElementIaBody(val retenu: Boolean)

@Serializable
data class PreparerMessageIaBody(val consigne: String, @SerialName("fil_id") val filId: String? = null, @SerialName("eleve_id") val eleveId: String? = null)

/** `POST /ia/messages/preparer` : la carte à ouvrir. **Rien n'est envoyé.** */
@Serializable
data class MessagePrepareIa(@SerialName("brouillon_id") val brouillonId: String, val apercu: String = "", val mention: String = "")

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
/** `POST /ia/assiduite/declaration` : la phrase recopiée ou dictée, ni conservée ni envoyée à un modèle. */
@Serializable
data class PhraseAbsenceIaBody(val texte: String)

@Serializable
data class AppelantIa(val id: String, val nom: String)

@Serializable
data class CandidatAbsenceIa(val id: String, val prenom: String, val nom: String, val classe: String? = null, val appelants: List<AppelantIa> = emptyList())

@Serializable
data class MotifIa(val code: String, val libelle: String)

/** Proposition lue dans la phrase : la personne complète, puis prépare la carte à confirmer. */
@Serializable
data class PropositionAbsenceIa(
    val refus: String? = null,
    val eleves: List<CandidatAbsenceIa> = emptyList(),
    @SerialName("a_choisir") val aChoisir: Boolean = true,
    val debut: String? = null,
    val fin: String? = null,
    val moment: String = "journee",
    val motifs: List<MotifIa> = emptyList(),
)

@Serializable
data class ParametreIaBody(val nom: String, val uuid: String? = null, val date: String? = null, val code: String? = null)

@Serializable
data class PreparerBrouillonIaBody(val commande: String, val parametres: List<ParametreIaBody>)

/** Demande de carte, ou ce qu'il reste à compléter. */
data class DemandeAbsenceIa(val corps: PreparerBrouillonIaBody? = null, val manque: String? = null)

object AbsenceAnnoncee {
    const val COMMANDE = "assiduite.absence.declarer"
    const val PHRASE_MAX = 1000
    val MOMENTS = listOf("journee" to "Journée entière", "matin" to "Matin", "apres_midi" to "Après-midi")

    fun ouverte(droits: List<Droit>): Boolean = droits.any { it.action == "absences.declarer" && it.portee == "etablissement" }

    fun refus(code: String): String = when (code) {
        "qualification" -> "Justifier ou effacer une absence se fait à l'écran de la vie scolaire, pas par une phrase."
        "motif" -> "L'assistant ne donne pas le motif d'une absence ni d'information de santé."
        else -> "Cette phrase contient des consignes : elle n'est pas traitée."
    }

    fun libelleEleve(e: CandidatAbsenceIa): String = "${e.prenom} ${e.nom}" + (e.classe?.let { " ($it)" } ?: "")

    private val JOUR = Regex("\\d{4}-\\d{2}-\\d{2}")

    fun demande(eleve: String?, appelant: String?, debut: String, fin: String, moment: String, motif: String?): DemandeAbsenceIa {
        val manque = when {
            eleve == null -> "Choisissez l'élève."
            appelant == null -> "Choisissez le responsable qui prévient."
            !JOUR.matches(debut) -> "Indiquez le premier jour (AAAA-MM-JJ)."
            !JOUR.matches(fin) -> "Indiquez le dernier jour (AAAA-MM-JJ)."
            motif == null -> "Choisissez le motif."
            debut != fin && moment != "journee" -> "Une demi-journée ne porte que sur un seul jour."
            else -> null
        }
        if (manque != null) return DemandeAbsenceIa(manque = manque)
        return DemandeAbsenceIa(
            PreparerBrouillonIaBody(
                COMMANDE,
                listOf(
                    ParametreIaBody("eleve_id", uuid = eleve), ParametreIaBody("appelant_id", uuid = appelant),
                    ParametreIaBody("debut", date = debut), ParametreIaBody("fin", date = fin),
                    ParametreIaBody("moment", code = moment), ParametreIaBody("motif", code = motif),
                ),
            ),
        )
    }
}

/** `POST /ia/assiduite/appel` : l'appel dicté, lu contre une feuille. Rien n'est écrit. */
@Serializable
data class DicterAppelIaBody(@SerialName("appel_id") val appelId: String, val texte: String)

@Serializable
data class MarqueDicteeIa(@SerialName("eleve_id") val eleveId: String, val nom: String, val etat: String, val minutes: Int? = null)

@Serializable
data class PropositionAppelIa(
    val refus: String? = null,
    val marques: List<MarqueDicteeIa> = emptyList(),
    val ambigus: List<String> = emptyList(),
    @SerialName("a_verifier") val aVerifier: Boolean = false,
    @SerialName("tous_presents") val tousPresents: Boolean = false,
    @SerialName("hors_ia") val horsIa: Boolean = false,
)

object AppelDicte {
    fun libelle(m: MarqueDicteeIa): String = m.nom + " : " + when {
        m.etat == "absent" -> "absent"
        m.minutes != null -> "retard de ${m.minutes} min"
        else -> "retard, durée à préciser à la main"
    }

    /** Ce qui peut être pointé tel quel : un retard sans durée se saisit à la main. */
    fun applicables(p: PropositionAppelIa): List<MarqueDicteeIa> = p.marques.filter { it.etat == "absent" || it.minutes != null }

    /** Ce qu'il reste à faire à la main. */
    fun reste(p: PropositionAppelIa): List<String> = buildList {
        p.ambigus.forEach { add("Qui ? $it : pointez à la main.") }
        if (p.aVerifier) add("Une partie de la phrase n'est pas claire : relisez la feuille.")
        if (p.horsIa) add("Certains élèves ne passent pas par l'assistant : pointez-les à la main.")
        if (p.refus == null && p.marques.isEmpty() && !p.tousPresents) add("Aucun élève de la feuille reconnu.")
    }
}

object AssistantIa {
    const val PREFIXE_CHEMINS = "/ia/"

    /** Longueur maximale du texte confié à l'assistant (`TEXTE_IA_MAX` côté serveur) : le serveur la refuse au-delà. */
    const val TEXTE_MAX = 4000

    const val TACHE_REFORMULER = "texte.reformuler"
    const val TACHE_QUESTION = "document.repondre"
    const val TACHE_MESSAGE = "message.preparer"

    val MODULE = Module("ASSISTANT_IA", "Assistant", 255, "assistant")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.aEtablissement("ia.utiliser") }

    /** Mention de repli si le serveur n'en renvoie pas : elle ne doit jamais manquer à l'écran. */
    const val MENTION_PAR_DEFAUT = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."

    fun mention(m: String?): String = m?.takeIf { it.isNotBlank() } ?: MENTION_PAR_DEFAUT

    fun tacheOuverte(e: EtatIa, code: String): Boolean = e.actif && e.taches.any { it.code == code && it.ouverte }

    fun resumeEtat(e: EtatIa): String = when {
        !e.actif -> "L'assistant n'est pas activé dans votre établissement."
        e.taches.none { it.ouverte } -> "Aucune fonction n'est ouverte pour votre profil."
        !e.modeleBranche -> "Mode sans modèle : seules les fonctions qui n'en ont pas besoin répondent."
        else -> "L'assistant est actif. Les échanges ne sont pas conservés au-delà de ${e.conservationJours} jour${if (e.conservationJours > 1) "s" else ""}."
    }

    fun libelleQuota(c: ConsommationIa): String = when {
        c.quotaJour <= 0 -> "Aucune demande autorisée aujourd'hui."
        c.quotaRestant <= 0 -> "Quota du jour atteint (${c.quotaJour} demandes)."
        else -> "Il vous reste ${c.quotaRestant} demande${if (c.quotaRestant > 1) "s" else ""} sur ${c.quotaJour} aujourd'hui."
    }

    fun libelleMode(r: ReponseTacheIa): String = if (r.mode == "avec_modele") "Produit par une IA" else "Réponse automatique, sans modèle"

    /** Texte tapé prêt à envoyer : espaces de bord retirés ; `null` si vide ou trop long (le serveur refuserait). */
    fun texteValide(saisie: String): String? = saisie.trim().takeIf { it.isNotEmpty() && it.length <= TEXTE_MAX }

    fun compteur(saisie: String): String = "${saisie.length} / $TEXTE_MAX"

    fun libelleSource(s: SourceDocumentIa): String = s.titre

    fun resumeQuestion(r: ReponseDocumentIa): String = when {
        r.sources.isEmpty() -> "Je n'ai rien trouvé dans les documents de l'établissement."
        r.reponse == null -> "Documents trouvés (aucune réponse rédigée) :"
        else -> r.reponse
    }

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    fun titreConversation(c: ConversationIa): String = c.titre.ifBlank { "Conversation sans titre" }

    fun detailConversation(c: ConversationIa): String =
        buildList {
            if (c.majLe.isNotBlank()) add("mise à jour le ${jour(c.majLe)}")
            if (c.effacerApres.isNotBlank()) add("effacée le ${jour(c.effacerApres)}")
            if (c.eleveId != null) add("sur un élève")
        }.joinToString(" · ")

    fun libelleAuteur(m: MessageIa): String = if (m.auteur == "assistant") "Assistant (IA)" else "Vous"

    /** Les plus récentes d'abord ; ordre stable (identifiant) à date égale. */
    fun conversationsTriees(l: List<ConversationIa>): List<ConversationIa> =
        l.sortedWith(compareByDescending<ConversationIa> { it.majLe }.thenBy { it.id })

    fun messagesTries(l: List<MessageIa>): List<MessageIa> = l.sortedBy { it.rang }

    /** Un brouillon ne se confirme que s'il est encore ouvert et qu'au moins un élément reste retenu (ou qu'il n'en a aucun). */
    fun confirmable(b: BrouillonIa): Boolean = b.etat == "propose" && (b.elements.isEmpty() || b.elements.any { it.retenu })

    fun libelleEtatBrouillon(b: BrouillonIa): String = when (b.etat) {
        "propose" -> "À confirmer"
        "confirme" -> "Confirmé, en cours d'exécution"
        "execute" -> "Confirmé et exécuté"
        "refuse_reverification" -> "Refusé : la situation a changé"
        "echec" -> "Échec de l'exécution"
        "abandonne" -> "Abandonné"
        "expire" -> "Expiré"
        else -> b.etat
    }

    fun libelleNiveau(n: String): String = when (n) {
        "N1" -> "Niveau 1"
        "N2" -> "Niveau 2"
        "N3" -> "Niveau 3 : confirmation renforcée"
        else -> n
    }

    /** Ce que dit l'écran après une confirmation. `refuse_reverification` : la situation a changé, on relit le nouvel aperçu. */
    fun messageIssue(i: IssueConfirmationIa): String = when (i.issue) {
        "execute" -> "Fait. L'action a été exécutée sous votre nom."
        "refuse_reverification" -> "La situation a changé depuis la préparation : rien n'a été exécuté. Relisez le nouvel aperçu."
        else -> "Résultat inattendu : rien n'a été exécuté."
    }

    fun intentionConfirmation(id: String): String = "ia-confirme:$id"
    fun intentionAbandon(id: String): String = "ia-abandon:$id"
    fun intentionEfface(id: String): String = "ia-efface:$id"
    fun intentionElement(id: String, rang: Int): String = "ia-element:$id:$rang"
    fun intentionMessage(filId: String, consigne: String): String = "ia-message:$filId:${consigne.hashCode()}"

    fun cheminBrouillon(id: String) = "/ia/brouillons/${ApiClient.seg(id)}"
}

// ---------- Appels ----------

suspend fun ApiClient.etatIa(): EtatIa = get("/ia/etat", EtatIa.serializer())

suspend fun ApiClient.consommationIa(): ConsommationIa = get("/ia/consommation", ConsommationIa.serializer())

suspend fun ApiClient.lancerTacheIa(tache: String, texte: String, cle: String? = null): ReponseTacheIa =
    post("/ia/taches/${ApiClient.seg(tache)}", json.encodeToString(DemandeTacheIaBody.serializer(), DemandeTacheIaBody(texte)), ReponseTacheIa.serializer(), cle = cle)

suspend fun ApiClient.questionDocumentIa(question: String, cle: String? = null): ReponseDocumentIa =
    post("/ia/documents/question", json.encodeToString(QuestionDocumentIaBody.serializer(), QuestionDocumentIaBody(question)), ReponseDocumentIa.serializer(), cle = cle)

suspend fun ApiClient.conversationsIa(): List<ConversationIa> =
    get("/ia/conversations", ListSerializer(ConversationIa.serializer()))

suspend fun ApiClient.conversationIa(id: String): ConversationCompleteIa =
    get("/ia/conversations/${ApiClient.seg(id)}", ConversationCompleteIa.serializer())

suspend fun ApiClient.effacerConversationIa(id: String, cle: String? = null) {
    envoyerSansReponse("DELETE", "/ia/conversations/${ApiClient.seg(id)}", null, cle)
}

suspend fun ApiClient.brouillonIa(id: String): BrouillonIa = get(AssistantIa.cheminBrouillon(id), BrouillonIa.serializer())

/** Le serveur refuse tout corps sur la confirmation : aucun paramètre n'est envoyé. */
suspend fun ApiClient.confirmerBrouillonIa(id: String, cle: String? = null): IssueConfirmationIa =
    postSansCorps("${AssistantIa.cheminBrouillon(id)}/confirmer", IssueConfirmationIa.serializer(), cle)

suspend fun ApiClient.abandonnerBrouillonIa(id: String, cle: String? = null) {
    envoyerSansReponse("POST", "${AssistantIa.cheminBrouillon(id)}/abandonner", null, cle)
}

suspend fun ApiClient.retenirElementIa(id: String, rang: Int, retenu: Boolean, cle: String? = null) {
    envoyerSansReponse(
        "POST", "${AssistantIa.cheminBrouillon(id)}/elements/$rang/retenir",
        json.encodeToString(RetenirElementIaBody.serializer(), RetenirElementIaBody(retenu)), cle,
    )
}

/** Ce que l'ENT lit dans la phrase : rien n'est écrit. */
suspend fun ApiClient.lireAbsenceIa(texte: String): PropositionAbsenceIa =
    post("/ia/assiduite/declaration", json.encodeToString(PhraseAbsenceIaBody.serializer(), PhraseAbsenceIaBody(texte)), PropositionAbsenceIa.serializer())

/** Ce que l'ENT lit dans l'appel dicté : rien n'est écrit. */
suspend fun ApiClient.dicterAppelIa(appelId: String, texte: String): PropositionAppelIa =
    post("/ia/assiduite/appel", json.encodeToString(DicterAppelIaBody.serializer(), DicterAppelIaBody(appelId, texte)), PropositionAppelIa.serializer())

/** Prépare la carte à confirmer. */
suspend fun ApiClient.preparerBrouillonIa(b: PreparerBrouillonIaBody, cle: String? = null): BrouillonIa =
    post("/ia/brouillons", json.encodeToString(PreparerBrouillonIaBody.serializer(), b), BrouillonIa.serializer(), cle = cle)

/** Prépare la réponse à un fil de messagerie : une carte de brouillon, **rien n'est envoyé**. */
suspend fun ApiClient.preparerMessageIa(filId: String, consigne: String, cle: String? = null): MessagePrepareIa =
    post("/ia/messages/preparer", json.encodeToString(PreparerMessageIaBody.serializer(), PreparerMessageIaBody(consigne, filId = filId)), MessagePrepareIa.serializer(), cle = cle)
