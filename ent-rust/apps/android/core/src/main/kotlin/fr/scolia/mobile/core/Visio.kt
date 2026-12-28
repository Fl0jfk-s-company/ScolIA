package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/**
 * « Aujourd'hui en visio » (socle 33, VI9) : salles du jour, appels entre collègues, salle d'attente, admission, sortie.
 * Le serveur décide de chaque entrée ; le jeton média ne sort jamais de [EntreeVisio] et ne se garde nulle part.
 * Sources : `ent-api/src/visio_classe.rs`, `ent-db/src/visio_classe.rs`. Jamais de cache hors ligne. Miroir : `Visio.swift`.
 */
object Visio {
    val MODULE = Module("VISIO", "Visio", 83, "video")

    /** Comme le web : personnels, familles et élèves. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { true }

    /** La sonnerie dure peu : appels relus souvent ; la salle (présents, attente) toutes les 5 secondes. */
    const val RELECTURE_MS = 5_000L

    const val AUCUNE_SALLE = "Aucune salle aujourd'hui. Vos cours à distance, rendez-vous et réunions en visio apparaissent ici le jour même."
    const val RAPPEL = "Caméra jamais obligatoire. Rien n'est enregistré."
    const val ATTENTE = "Vous êtes dans la salle d'attente : vous entrerez dès que l'hôte vous aura admis."
    const val SALLE_FERMEE = "La salle a été fermée, ou l'hôte vous en a fait sortir."
    const val SALLE_INTROUVABLE = "Cette salle n'est pas accessible : elle n'existe plus, n'est pas confirmée, ou n'est pas la vôtre."
    const val APPEL_INDISPONIBLE = "Cet appel n'est plus disponible."
    const val APPEL_IMPOSSIBLE = "Cette conversation ne permet pas d'appeler."
    const val PERSONNE_EN_ATTENTE = "Personne n'attend pour le moment."

    fun libelleContexte(contexte: String): String = when (contexte) {
        "seance" -> "Cours à distance"
        "rdv" -> "Rendez-vous"
        "reunion" -> "Réunion"
        "conseil" -> "Conseil de classe"
        "instance" -> "Instance"
        "permanence" -> "Permanence"
        else -> "Salle"
    }

    fun libelleEntree(hote: Boolean): String = if (hote) "Ouvrir la salle" else "Rejoindre"

    fun estHote(role: String?): Boolean = role == "hote" || role == "cohote"

    fun libelleParticipant(p: ParticipantSalle): String {
        val role = when (p.role) {
            "hote" -> " (hôte)"
            "cohote" -> " (co-hôte)"
            "observateur" -> " (observateur)"
            else -> ""
        }
        return "${p.nom}$role${if (p.invite) ", sans compte" else ""}"
    }

    fun enAttente(l: List<ParticipantSalle>) = l.filter { !it.admis }

    fun presents(l: List<ParticipantSalle>) = l.filter { it.admis }

    /** « Paul Durand, au sujet de Lina Durand » : le nom de la famille attendue, pour les rendez-vous d'un enseignant. */
    fun avecQui(c: CreneauEnseignant): String {
        val eleve = listOfNotNull(c.elevePrenom, c.eleveNom).joinToString(" ")
        val responsable = c.responsableNom
        return when {
            responsable != null && eleve.isNotEmpty() -> "$responsable, au sujet de $eleve"
            responsable != null -> responsable
            eleve.isNotEmpty() -> "Famille de $eleve"
            else -> "Famille"
        }
    }

    /** Libellé d'une salle : la famille attendue si on la connaît, sinon le type de salle. */
    fun libelle(s: SalleDuJour, creneaux: List<CreneauEnseignant>): String =
        creneaux.firstOrNull { it.creneauId == s.contexteId }?.let(::avecQui) ?: libelleContexte(s.contexte)

    /** Message d'un échec d'entrée, selon ce qu'on essayait de faire. */
    fun messageErreur(source: SourceVisio, e: Exception): String = when {
        e is ErreurApi.Introuvable -> when (source) {
            is SourceVisio.Appeler -> APPEL_IMPOSSIBLE
            is SourceVisio.Decrocher -> APPEL_INDISPONIBLE
            is SourceVisio.Salle -> SALLE_INTROUVABLE
        }
        else -> VisioRdv.messageErreur(e)
    }
}

/** D'où l'on entre dans une salle. */
sealed interface SourceVisio {
    data class Salle(val contexte: String, val id: String) : SourceVisio
    data class Appeler(val conversationId: String) : SourceVisio
    data class Decrocher(val appelId: String) : SourceVisio
}

@Serializable
data class SalleDuJour(
    val contexte: String,
    @SerialName("contexte_id") val contexteId: String,
    val debut: String,
    val fin: String,
    val hote: Boolean,
)

@Serializable
data class AppelEntrant(
    @SerialName("appel_id") val appelId: String,
    @SerialName("conversation_id") val conversationId: String,
    val appelant: String,
    val le: String,
)

@Serializable
data class ParticipantSalle(
    @SerialName("personne_id") val personneId: String,
    val nom: String,
    val role: String,
    val invite: Boolean = false,
    val admis: Boolean = false,
)

@Serializable
data class EtatSalle(
    val role: String,
    val participants: List<ParticipantSalle> = emptyList(),
)

@Serializable
data class CreneauEnseignant(
    @SerialName("creneau_id") val creneauId: String,
    @SerialName("eleve_prenom") val elevePrenom: String? = null,
    @SerialName("eleve_nom") val eleveNom: String? = null,
    @SerialName("responsable_nom") val responsableNom: String? = null,
)

@Serializable
private data class Admission(@SerialName("personne_id") val personneId: String, val admettre: Boolean)

@Serializable
private data class ReponseAppel(val accepte: Boolean)

suspend fun ApiClient.visioDuJour(): List<SalleDuJour> = get("/visio/du-jour", ListSerializer(SalleDuJour.serializer()))

suspend fun ApiClient.visioAppelsEntrants(): List<AppelEntrant> =
    get("/visio/appels/entrants", ListSerializer(AppelEntrant.serializer()))

suspend fun ApiClient.visioMesCreneaux(): List<CreneauEnseignant> =
    get("/rencontres/mes-creneaux", ListSerializer(CreneauEnseignant.serializer()))

/** Demande à entrer (salle), lance un appel ou y répond. On peut redemander tant qu'on est en salle d'attente. */
suspend fun ApiClient.visioEntrer(source: SourceVisio): EntreeVisio = when (source) {
    is SourceVisio.Salle ->
        post("/visio/salles/${ApiClient.seg(source.contexte)}/${ApiClient.seg(source.id)}/rejoindre", "{}", EntreeVisio.serializer())
    is SourceVisio.Appeler ->
        post("/visio/appels/conversation/${ApiClient.seg(source.conversationId)}", "{}", EntreeVisio.serializer())
    is SourceVisio.Decrocher ->
        post("/visio/appels/${ApiClient.seg(source.appelId)}/reponse", json.encodeToString(ReponseAppel.serializer(), ReponseAppel(true)), EntreeVisio.serializer())
}

suspend fun ApiClient.visioRefuser(appelId: String) =
    envoyerSansReponse("POST", "/visio/appels/${ApiClient.seg(appelId)}/reponse", json.encodeToString(ReponseAppel.serializer(), ReponseAppel(false)))

suspend fun ApiClient.visioEtat(sessionId: String): EtatSalle = get("/visio/sessions/${ApiClient.seg(sessionId)}", EtatSalle.serializer())

suspend fun ApiClient.visioAdmettre(sessionId: String, personneId: String, admettre: Boolean) =
    envoyerSansReponse("POST", "/visio/sessions/${ApiClient.seg(sessionId)}/admission", json.encodeToString(Admission.serializer(), Admission(personneId, admettre)))

suspend fun ApiClient.visioQuitter(sessionId: String) =
    envoyerSansReponse("POST", "/visio/sessions/${ApiClient.seg(sessionId)}/quitter", "{}")

suspend fun ApiClient.visioTerminer(sessionId: String) =
    envoyerSansReponse("POST", "/visio/sessions/${ApiClient.seg(sessionId)}/terminer", "{}")
