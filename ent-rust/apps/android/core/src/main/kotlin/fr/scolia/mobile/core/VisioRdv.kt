package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.time.Duration
import java.time.Instant

/**
 * Visioconférence d'un rendez-vous (socle 33, lot VI1c) : la famille « rejoint » son rendez-vous parents-professeurs réservé.
 * Le serveur décide de tout (rendez-vous réservé par moi, fenêtre d'ouverture, salle d'attente, droit `visio.entrer`) et ne
 * rend l'adresse du serveur média et le jeton qu'une fois l'entrée permise ; le jeton ne se garde nulle part (ni disque, ni
 * journal, ni état sauvegardé) et n'est jamais affiché. L'organisation des rencontres reste sur le web (D-003).
 * Le média passe par le SDK LiveKit natif (Apache-2.0), branché dans l'appli (module `:app`), pas dans ce noyau.
 * Miroir : `VisioRdv.swift`.
 */
object VisioRdv {
    /** Ouverture indicative du bouton : 10 minutes avant le début, jusqu'à 15 minutes après la fin (règles du serveur, R-VI10). Le serveur reste juge. */
    val AVANT: Duration = Duration.ofMinutes(10)
    val APRES: Duration = Duration.ofMinutes(15)

    /** En salle d'attente, on redemande à entrer toutes les 7 secondes tant que l'écran est ouvert. */
    const val RELANCE_ATTENTE_MS = 7_000L

    /**
     * Aucun écran enseignant n'ouvre encore la salle : « Rejoindre » échouerait à chaque appui. Passer à `true` quand cet écran
     * existe et que le créneau dit s'il est en visio (aujourd'hui un rendez-vous en présence n'est pas distinguable).
     */
    const val ECRAN_ENSEIGNANT_LIVRE = false

    const val ATTENTE = "attente"
    const val ADMIS = "admis"

    const val MESSAGE_ATTENTE = "Vous êtes dans la salle d'attente : l'enseignant va vous admettre."
    const val MESSAGE_INDISPONIBLE = "La visioconférence n'est pas disponible pour le moment."
    const val MESSAGE_ADRESSE_REFUSEE = "Le serveur de visioconférence indique une adresse non sécurisée : connexion refusée."

    /** Le bouton « Rejoindre » est proposé pour mon rendez-vous, de [AVANT] avant le début à [APRES] après la fin. */
    fun rejoignable(c: CreneauVu, maintenant: Instant, salleOuvrable: Boolean = ECRAN_ENSEIGNANT_LIVRE): Boolean {
        if (!salleOuvrable) return false
        if (!Rencontres.annulerPossible(c)) return false
        val debut = runCatching { Instant.parse(c.debut) }.getOrNull() ?: return false
        val fin = runCatching { Instant.parse(c.fin) }.getOrNull() ?: return false
        return !maintenant.isBefore(debut.minus(AVANT)) && maintenant.isBefore(fin.plus(APRES))
    }

    /** Adresse du serveur média : chiffrée (`wss://`) obligatoirement ; sinon refusée avant toute connexion. */
    fun adresseAcceptable(url: String?): Boolean = url != null && url.startsWith("wss://") && url.length > 8

    /** Ce que l'écran doit faire de la réponse du serveur. */
    sealed interface Issue {
        data object EnAttente : Issue
        data class Entree(val url: String, val jeton: String) : Issue
        data class Refus(val message: String) : Issue
    }

    fun issue(e: EntreeVisio): Issue = when {
        e.etat == ATTENTE -> Issue.EnAttente
        e.etat == ADMIS && !adresseAcceptable(e.url) -> Issue.Refus(MESSAGE_ADRESSE_REFUSEE)
        e.etat == ADMIS && !e.jeton.isNullOrBlank() -> Issue.Entree(e.url!!, e.jeton)
        else -> Issue.Refus(MESSAGE_INDISPONIBLE)
    }

    /** Message pour une erreur de transport ou de serveur (503 : serveur média non configuré). */
    fun messageErreur(e: Exception): String =
        if (e is ErreurApi.Refus && e.statut == 503) MESSAGE_INDISPONIBLE else e.message ?: MESSAGE_INDISPONIBLE
}

/** Réponse de `POST /visio/rdv/{creneau_id}/rejoindre` : `attente`, ou `admis` avec l'adresse, la salle et le jeton. */
@Serializable
data class EntreeVisio(
    val etat: String,
    val url: String? = null,
    val salle: String? = null,
    val jeton: String? = null,
    val role: String? = null,
    @SerialName("session_id") val sessionId: String? = null,
) {
    // Jamais le jeton dans un journal.
    override fun toString() = "EntreeVisio($etat)"
}

/** Demande à entrer dans la salle du rendez-vous. Pas de clé d'idempotence : on peut redemander (salle d'attente). */
suspend fun ApiClient.rejoindreVisio(creneauId: String): EntreeVisio =
    post("/visio/rdv/${ApiClient.seg(creneauId)}/rejoindre", "{}", EntreeVisio.serializer())
