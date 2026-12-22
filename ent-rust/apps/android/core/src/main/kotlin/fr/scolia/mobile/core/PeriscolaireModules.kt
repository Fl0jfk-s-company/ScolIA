package fr.scolia.mobile.core

/**
 * Les trois modules du périscolaire et des transports (socle 43) dans le registre de modules : l'appel d'une activité,
 * « qui monte à quel arrêt » (personnel) et les activités de l'enfant (famille). Le reste reste sur le web (D-003).
 */
object PeriscolaireModules {
    /** L'appel d'une activité du soir : qui lit ou gère les activités (`periscolaire.lire` ou `periscolaire.gerer`). */
    val ACTIVITES = Module("PERISCOLAIRE", "Activités", 211, "calendrier")

    /** Qui monte à quel arrêt de transport (`transport.lire` ou `transport.gerer`). */
    val TRANSPORT = Module("TRANSPORT", "Transports", 212, "liste")

    /** Côté famille : inscrire ou retirer l'enfant d'une activité, prochaines séances. */
    val ACTIVITES_ENFANT = Module("ACTIVITES_ENFANT", "Activités de l'enfant", 213, "calendrier")

    val DECLARATION_ACTIVITES: DeclarationModule = declarer(ACTIVITES) { c ->
        c.profil == Profil.PERSONNEL && (c.a("periscolaire.lire") || c.a("periscolaire.gerer"))
    }

    val DECLARATION_TRANSPORT: DeclarationModule = declarer(TRANSPORT) { c ->
        c.profil == Profil.PERSONNEL && (c.a("transport.lire") || c.a("transport.gerer"))
    }

    val DECLARATION_ACTIVITES_ENFANT: DeclarationModule = declarer(ACTIVITES_ENFANT) { c -> c.profil == Profil.FAMILLE }
}
