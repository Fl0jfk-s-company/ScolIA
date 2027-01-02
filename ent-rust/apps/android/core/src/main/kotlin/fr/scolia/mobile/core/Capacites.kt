package fr.scolia.mobile.core

/**
 * Famille de profil : sert uniquement à choisir la **source des données** (l'élève lui-même,
 * l'enfant d'une famille, ou les classes du personnel), jamais à décider des écrans du
 * personnel : ceux-ci découlent des droits renvoyés par le serveur.
 */
enum class Profil { ELEVE, FAMILLE, PERSONNEL }

data class Espace(
    val profil: Profil,
    val modules: List<Module>,
    /** Passkey à enrôler avant tout (D-009) : seul l'écran d'enrôlement est accessible. */
    val enrolementRequis: Boolean,
    /** Le personnel a une portée « mes classes / mes groupes » (cours, appel, cahier de textes). */
    val enseigne: Boolean = false,
    /** Droit `discipline.observer` : « Noter un fait » depuis la fiche d'appel (affichage seulement, le serveur juge). */
    val observe: Boolean = false,
    /** Droit `punitions.donner` : exclusion de cours et punition depuis la ligne d'appel (affichage seulement, le serveur juge). */
    val punit: Boolean = false,
    /** Droit `incidents.declarer` : déclarer un incident depuis la ligne d'appel (affichage seulement). */
    val incident: Boolean = false,
    /** Droit `edt.maintenant_lire` : demander dans l'annuaire si un collègue est là (affichage seulement, le serveur juge). */
    val presence: Boolean = false,
    /** Droit `internat.appel.valider` : bouton « Valider l'appel » de nuit (affichage seulement). */
    val valideInternat: Boolean = false,
    /** Droit `visio.appeler` : bouton « Appeler » d'une conversation entre collègues (affichage seulement, le serveur juge). */
    val appelle: Boolean = false,
    /** Droit `discipline.retenues.gerer` sur l'établissement : « Retenues à suivre » (affichage seulement). */
    val suitRetenues: Boolean = false,
) {
    /** Onglets de la barre du bas (4 au plus + « Plus »). */
    val onglets: List<Module> get() = modules.take(4)
    val autres: List<Module> get() = modules.drop(4)
    fun contient(m: Module) = m in modules
}

/**
 * Déduit les écrans d'après `GET /auth/me` et `GET /roles/mes-droits`.
 *
 * - **Personnel** (tout rôle sauf élève et parent) : écrans calculés **uniquement** à partir des
 *   actions et portées renvoyées par le serveur (D-017) ; aucun nom de rôle n'est codé en dur,
 *   un rôle libre créé par l'établissement obtient donc les bons écrans.
 * - **Élève et famille** : `droits_effectifs` ne renvoie aucun droit pour eux (garde-fou « hors
 *   rôles libres », lien légal) ; seul le type de compte (`/auth/me`) distingue ces deux cas.
 *
 * Ce n'est **que de l'affichage** : chaque appel reste contrôlé par le serveur
 * (D-003, D-017). Un module affiché à tort renverra 403, géré proprement.
 */
object Capacites {
    private val PORTEES_ENSEIGNANT = setOf("mes_classes", "mes_groupes")

    fun espacePour(me: Me, droits: List<Droit>): Espace {
        val profil = profilDe(me)
        if (me.portee == "enrolement") return Espace(profil, listOf(Module.PROFIL), true)

        val enseigne = profil == Profil.PERSONNEL && droits.any { it.portee in PORTEES_ENSEIGNANT }
        val visibles = linkedSetOf<Module>()
        // Les déclarations sont jugées dans l'ordre d'affichage ; une règle peut lire celles déjà retenues.
        for (d in RegistreModules.declarations.sortedBy { it.module.ordre }) {
            if (d.visiblePour(ContexteModule(profil, droits, enseigne, visibles, me.eleveMajeur))) visibles += d.module
        }
        val observe = profil == Profil.PERSONNEL && droits.any { it.action == "discipline.observer" }
        val punit = profil == Profil.PERSONNEL && droits.any { it.action == "punitions.donner" }
        val incident = profil == Profil.PERSONNEL && droits.any { it.action == "incidents.declarer" }
        val presence = profil == Profil.PERSONNEL && droits.any { it.action == "edt.maintenant_lire" }
        val valideInternat = profil == Profil.PERSONNEL && droits.any { it.action == "internat.appel.valider" }
        val appelle = profil == Profil.PERSONNEL && droits.any { it.action == "visio.appeler" }
        return Espace(profil, ordreNavigation(visibles.toList()), false, enseigne, observe, punit, incident, presence, valideInternat, appelle,
            suitRetenues = profil == Profil.PERSONNEL && MesPunitions.voitASuivre(droits))
    }

    /** Élève (compte lié à un élève) ou parent ; tout autre compte est du personnel. */
    fun profilDe(me: Me): Profil {
        val role = me.role.lowercase()
        return when {
            role == "eleve" || me.eleveId != null -> Profil.ELEVE
            role == "parent" -> Profil.FAMILLE
            else -> Profil.PERSONNEL
        }
    }

    /** Les actions du quotidien d'abord (priorité déclarée par le module), « Mon compte » toujours en dernier. */
    private fun ordreNavigation(modules: List<Module>): List<Module> {
        val tri = modules.sortedBy { mod -> RegistreModules.priorite(mod) ?: Int.MAX_VALUE }
        return tri.filter { it != Module.PROFIL } + modules.filter { it == Module.PROFIL }
    }
}

/**
 * Bandeaux de sécurité de la coquille (M3 et M5 de MB1), calculés ici pour être testés hors Android.
 * Ils informent sans bloquer : le serveur reste seul juge de la durée de session (MB0, DS2).
 */
enum class Avertissement(val titre: String, val texte: String) {
    /** Session ouverte sans passkey : le serveur lui donne la durée du web (quelques heures), pas celle du mobile. */
    SESSION_COURTE(
        "Session courte",
        "Vous êtes connecté sans passkey : la session expirera dans quelques heures. Connectez-vous avec une passkey (à créer dans « Mon compte » si besoin) pour rester connecté sur ce téléphone.",
    ),

    /** Aucun code ni biométrie sur l'appareil : ScolIA ne peut pas se verrouiller (D-011). */
    APPAREIL_SANS_VERROU(
        "Téléphone sans verrouillage",
        "Ce téléphone n'a ni code ni empreinte : ScolIA ne peut pas se verrouiller. Activez un verrouillage d'écran dans les réglages pour protéger les données des élèves.",
    );

    companion object {
        fun pour(me: Me, appareilSansVerrou: Boolean): List<Avertissement> = buildList {
            if (me.portee == "complete" && me.assurance != "passkey") add(SESSION_COURTE)
            if (appareilSansVerrou) add(APPAREIL_SANS_VERROU)
        }
    }
}
