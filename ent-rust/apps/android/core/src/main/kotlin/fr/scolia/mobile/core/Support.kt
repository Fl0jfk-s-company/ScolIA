package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonObject

// ---------- Support ScolIA (socle 28, MS8) ----------
// Source : `ent-types/src/support_editeur.rs`, routes `/support*`. L'équipe de l'éditeur ne voit aucune donnée sans l'accord de la
// direction : l'accord exige le mot de passe ou la passkey, le refus et la coupure se font d'un geste. Jamais en cache.

@Serializable
data class MessageSupport(val auteur: String = "", val editeur: Boolean = false, val texte: String = "", val le: String = "")

@Serializable
data class DemandeSupport(
    val id: String,
    val numero: Int = 0,
    val categorie: String = "",
    val gravite: String = "",
    val objet: String = "",
    val etat: String = "",
    @SerialName("ouverte_par") val ouvertePar: String = "",
    @SerialName("prise_par") val prisePar: String? = null,
    @SerialName("echeance_le") val echeanceLe: String = "",
    @SerialName("en_retard") val enRetard: Boolean = false,
    val messages: List<MessageSupport> = emptyList(),
)

@Serializable
data class ConsultationSupport(val domaine: String = "", val lignes: Int = 0, @SerialName("noms_visibles") val nomsVisibles: Boolean = false, val le: String = "")

@Serializable
data class AutorisationSupport(
    val id: String,
    @SerialName("demande_numero") val demandeNumero: Int = 0,
    @SerialName("demande_objet") val demandeObjet: String = "",
    val intervenant: String = "",
    val motif: String = "",
    val domaines: List<String> = emptyList(),
    @SerialName("duree_minutes") val dureeMinutes: Int = 0,
    @SerialName("noms_visibles") val nomsVisibles: Boolean = false,
    val sujet: String? = null,
    val etat: String = "",
    @SerialName("fin_le") val finLe: String? = null,
    val consultations: List<ConsultationSupport> = emptyList(),
)

@Serializable
data class UrgenceSupport(val intervenant: String = "", val motif: String = "", val le: String = "")

@Serializable
data class VueSupport(
    val demandes: List<DemandeSupport> = emptyList(),
    val autorisations: List<AutorisationSupport> = emptyList(),
    val urgences: List<UrgenceSupport> = emptyList(),
    @SerialName("peut_autoriser") val peutAutoriser: Boolean = false,
)

@Serializable
data class OuvrirDemandeSupport(
    val categorie: String,
    val gravite: String,
    val objet: String,
    val texte: String,
    @SerialName("ecran_code") val ecranCode: String = "mobile",
)

@Serializable
data class EcrireDemandeSupport(val texte: String)

@Serializable
data class ChangerDemandeSupport(val etat: String)

/** `motDePasse` : mot de passe actuel, ou preuve rendue par la passkey. Jamais journalisé. */
@Serializable
data class DeciderAutorisationSupport(val accorder: Boolean, @SerialName("mot_de_passe") val motDePasse: String? = null) {
    override fun toString() = "DeciderAutorisationSupport(accorder=$accorder)"
}

@Serializable
data class ConfirmerPasskeyBody(val token: String, val credential: JsonObject)

@Serializable
data class PreuveConfirmation(val preuve: String) {
    override fun toString() = "PreuveConfirmation"
}

object Support {
    val MODULE = Module("SUPPORT", "Support ScolIA", 139, "personne")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("support.demander") }

    const val OBJET_MAX = 120
    const val TEXTE_MAX = 2000
    const val PROMESSE = "L'équipe ScolIA ne voit aucune donnée sans l'accord de la direction. La santé et le suivi ne s'ouvrent jamais."
    const val SANS_NOM = "N'écrivez aucun nom d'élève : l'équipe demandera l'accès s'il lui en faut un."
    const val ACCORDE = "Accès accordé. Vous pouvez le couper à tout instant."
    const val REFUSE = "Accès refusé."
    const val COUPE = "Accès coupé."

    val CATEGORIES = listOf(
        "panne" to "Quelque chose ne marche pas",
        "usage" to "Comment faire ?",
        "donnees" to "Une donnée est fausse",
        "compte" to "Comptes et connexion",
        "facture" to "Contrat et facture",
        "autre" to "Autre",
    )
    val GRAVITES = listOf(
        "bloquant" to "Bloquant : le travail est arrêté",
        "genant" to "Gênant : on peut continuer",
        "question" to "Question",
    )

    fun etat(e: String): String = when (e) {
        "ouverte" -> "Ouverte"
        "prise" -> "Prise en charge"
        "attente" -> "Attend votre réponse"
        "resolue" -> "Résolue"
        "close" -> "Close"
        else -> "Autre"
    }

    fun domaine(d: String): String = when (d) {
        "comptes" -> "Comptes et connexions"
        "structure" -> "Classes et élèves inscrits"
        "absences" -> "Appel et absences"
        "notes" -> "Évaluations (sans les notes)"
        "facturation" -> "Factures (sans les coordonnées bancaires)"
        else -> "Autre"
    }

    fun etatAutorisation(a: AutorisationSupport): String = when (a.etat) {
        "demandee" -> "Attend votre décision"
        "accordee" -> "En cours" + (a.finLe?.let { ", se ferme le ${ParlerQuelquun.dateHeure(it)}" } ?: "")
        "terminee" -> "Terminé"
        "refusee" -> "Refusé"
        "revoquee" -> "Coupé"
        else -> "Autre"
    }

    fun duree(minutes: Int): String = when {
        minutes < 60 -> "$minutes minutes"
        minutes % 60 == 0 -> if (minutes == 60) "1 heure" else "${minutes / 60} heures"
        else -> "${minutes / 60} h ${"%02d".format(minutes % 60)}"
    }

    /** Ce que la direction accorde, en une phrase par ligne : quoi, sur qui, avec ou sans les noms, combien de temps. */
    fun portee(a: AutorisationSupport): List<String> = listOf(
        "Ce qui s'ouvre, en lecture seule : ${a.domaines.joinToString(", ") { domaine(it) }}",
        a.sujet?.let { "Limité à : $it" } ?: "Pour tout l'établissement",
        if (a.nomsVisibles) "Les noms sont visibles" else "Les noms sont masqués",
        "Pendant ${duree(a.dureeMinutes)} au plus",
    )

    /** Ce qui attend une réponse, puis ce qui est ouvert, puis l'historique. */
    fun trier(l: List<AutorisationSupport>): List<AutorisationSupport> =
        l.sortedBy { when (it.etat) { "demandee" -> 0; "accordee" -> 1; else -> 2 } }

    fun aDecider(v: VueSupport): Int = if (v.peutAutoriser) v.autorisations.count { it.etat == "demandee" } else 0

    fun rapport(a: AutorisationSupport): List<String> = a.consultations.map {
        "${ParlerQuelquun.dateHeure(it.le)} : ${domaine(it.domaine)}, ${it.lignes} ligne${if (it.lignes > 1) "s" else ""}" + if (it.nomsVisibles) ", noms visibles" else ""
    }

    fun ouverte(d: DemandeSupport): Boolean = d.etat != "close"

    fun valide(objet: String, texte: String): Boolean =
        objet.trim().length in 3..OBJET_MAX && texte.isNotBlank() && texte.trim().length <= TEXTE_MAX
}

suspend fun ApiClient.support(): VueSupport = get("/support", VueSupport.serializer())

/** Rend le numéro de la demande. */
suspend fun ApiClient.ouvrirDemandeSupport(corps: OuvrirDemandeSupport, cle: String? = null): Int =
    post("/support", json.encodeToString(OuvrirDemandeSupport.serializer(), corps), Int.serializer(), cle = cle)

suspend fun ApiClient.ecrireDemandeSupport(id: String, texte: String, cle: String? = null) =
    postSansReponse("/support/${ApiClient.seg(id)}/messages", json.encodeToString(EcrireDemandeSupport.serializer(), EcrireDemandeSupport(texte.trim())), cle)

/** `close`, ou `ouverte` pour rouvrir. */
suspend fun ApiClient.changerDemandeSupport(id: String, etat: String) =
    envoyerSansReponse("PUT", "/support/${ApiClient.seg(id)}", json.encodeToString(ChangerDemandeSupport.serializer(), ChangerDemandeSupport(etat)))

suspend fun ApiClient.deciderAutorisationSupport(id: String, corps: DeciderAutorisationSupport) =
    envoyerSansReponse("PUT", "/support/autorisations/${ApiClient.seg(id)}", json.encodeToString(DeciderAutorisationSupport.serializer(), corps))

suspend fun ApiClient.couperAutorisationSupport(id: String) = deleteSansReponse("/support/autorisations/${ApiClient.seg(id)}")

/** Passkey redemandée à la place du mot de passe : la preuve sert une fois, cinq minutes au plus. */
suspend fun ApiClient.confirmerParPasskey(passkey: AuthentificateurPasskey, rpId: String): String {
    val defi = post("/auth/passkey/confirmer/start", "{}", PasskeyChallenge.serializer())
    val reponse = passkey.signer(PasskeyPont.optionsConnexion(defi.options, rpId))
    val corps = ConfirmerPasskeyBody(defi.token, PasskeyPont.assertionPourServeur(reponse))
    return post("/auth/passkey/confirmer/finish", json.encodeToString(ConfirmerPasskeyBody.serializer(), corps), PreuveConfirmation.serializer()).preuve
}
