package fr.scolia.mobile.core

/**
 * Logique d'écran de l'acceptation d'une invitation d'agent (MB3c), sans aucune règle de droit : le serveur décide de
 * tout (jeton à usage unique, établissement, profil). Mêmes noms et mêmes cas côté Swift (`ParcoursInvitation`).
 */
object ParcoursInvitation {
    const val MOT_DE_PASSE_MIN = 12
    private const val LONGUEUR_JETON = 96

    /** Forme exacte du jeton émis par le serveur (96 caractères hexadécimaux minuscules) ; sinon, lien incomplet. */
    fun jetonValide(brut: String?): Boolean {
        val t = brut?.trim() ?: return false
        return t.length == LONGUEUR_JETON && t.all { it in '0'..'9' || it in 'a'..'f' }
    }

    sealed class Parcours {
        /** Identité existante : se connecter avec ce compte, puis confirmer le rattachement. */
        data object Rattacher : Parcours()

        /** Nouvelle identité : mot de passe choisi (adresse et nom en plus pour une invitation par QR code). */
        data class Creer(val parQr: Boolean) : Parcours()
    }

    fun parcours(a: InvitationAgentApercu): Parcours =
        if (a.identiteExistante) Parcours.Rattacher else Parcours.Creer(parQr = a.canal == "qr")

    sealed class Saisie {
        data class Ok(val acceptation: InvitationAgentAcceptation) : Saisie()
        data class Refus(val message: String) : Saisie()
    }

    /** Contrôle de confort d'une création de compte ; le serveur reste l'autorité. */
    fun saisieCreation(jeton: String, parQr: Boolean, motDePasse: String, confirmation: String, email: String, nom: String): Saisie {
        if (motDePasse.codePointCount(0, motDePasse.length) < MOT_DE_PASSE_MIN) {
            return Saisie.Refus("Le mot de passe doit contenir au moins 12 caractères.")
        }
        if (motDePasse != confirmation) return Saisie.Refus("Les deux mots de passe ne sont pas identiques.")
        if (!parQr) return Saisie.Ok(InvitationAgentAcceptation(jeton, motDePasse = motDePasse))
        val e = email.trim()
        val (local, domaine) = e.substringBefore('@', "") to e.substringAfter('@', "")
        if (local.isEmpty() || !domaine.contains('.') || e.any { it.isWhitespace() }) {
            return Saisie.Refus("Saisissez une adresse e-mail valide.")
        }
        if (nom.isBlank()) return Saisie.Refus("Saisissez votre nom.")
        return Saisie.Ok(InvitationAgentAcceptation(jeton, motDePasse = motDePasse, email = e, nomAffiche = nom.trim()))
    }

    fun rattachement(jeton: String) = InvitationAgentAcceptation(jeton, confirmerRattachement = true)
}
