package fr.scolia.mobile.core

/**
 * Écran de l'appli quotidienne (D-003). Un module est un **identifiant** (et non une énumération fermée) : en ajouter
 * un se fait dans un fichier neuf (sa [DeclarationModule]) plus une ligne alphabétique de [RegistreModules].
 *
 * @param name identifiant stable (jamais renommé : il sert d'empreinte aux tests de caractérisation).
 * @param ordre ordre d'affichage par défaut dans la navigation (croissant, pas de 10 pour laisser de la place).
 * @param icone nom neutre d'icône, résolu côté interface de chaque plateforme.
 */
data class Module(val name: String, val titre: String, val ordre: Int, val icone: String) {
    companion object {
        val ACCUEIL = Module("ACCUEIL", "Accueil", 10, "accueil")
        val APPEL = Module("APPEL", "Appel", 20, "appel")
        val VIE_SCOLAIRE = Module("VIE_SCOLAIRE", "Vie scolaire", 30, "vie_scolaire")
        val ABSENCES = Module("ABSENCES", "Absences", 40, "absences")
        val NOTES = Module("NOTES", "Notes", 50, "notes")
        val SAISIE_NOTES = Module("SAISIE_NOTES", "Saisir des notes", 60, "saisie_notes")
        val AGENDA = Module("AGENDA", "Cahier de textes", 70, "agenda")
        val EDT = Module("EDT", "Emploi du temps", 80, "edt")
        val MESSAGERIE = Module("MESSAGERIE", "Messages", 90, "messagerie")
        /** Formulaires publiés à remplir (socle 18) : la famille pour son enfant, l'élève pour lui-même. */
        val FORMULAIRES = Module("FORMULAIRES", "Formulaires", 100, "formulaires")
        /** Autorisations et consentements (socle 18, accords) : la famille décide, usage par usage, et peut retirer. Famille seulement. */
        val AUTORISATIONS = Module("AUTORISATIONS", "Autorisations", 105, "valide")
        val SIGNALER = Module("SIGNALER", "Signaler un incident", 110, "signaler")
        /** Matériel (socle 44, M6) : scanner une étiquette, signaler une panne, suivre ses demandes. */
        val MATERIEL = Module("MATERIEL", "Matériel", 120, "materiel")
        /** Inclusion (IN10a) : élèves accompagnés par l'AESH connecté. */
        val AESH = Module("AESH", "Mes élèves", 130, "aesh")
        /** Inclusion (IN10a) : aménagements de l'élève, ou de l'enfant pour une famille. */
        val MES_AMENAGEMENTS = Module("MES_AMENAGEMENTS", "Mes aménagements", 140, "mes_amenagements")
        /** Inclusion (IN10b) : liste du personnel qui lit les aménagements, avec accusé de lecture. */
        val ELEVES_AMENAGES = Module("ELEVES_AMENAGES", "Élèves à aménagement", 150, "eleves_amenages")
        /** Inclusion (IN10b) : convocations aux réunions de suivi, pour la famille et l'élève. */
        val MES_CONVOCATIONS = Module("MES_CONVOCATIONS", "Convocations", 160, "mes_convocations")
        /** Fiche élève allégée (socle 2, E10) : recherche, désignation, classe, pastilles autorisées. Personnel seulement. */
        val ELEVES = Module("ELEVES", "Élèves", 170, "eleves")
        /** Structure (socle 5) : mes classes, mes groupes et le calendrier de l'établissement, en lecture. */
        val MES_CLASSES = Module("MES_CLASSES", "Mes classes", 180, "mes_classes")
        val PROFIL = Module("PROFIL", "Mon compte", 10_000, "profil")
    }
}

/** Ce que sait une règle de visibilité : le profil, les droits du serveur, la portée enseignante et les modules déjà retenus. */
class ContexteModule(
    val profil: Profil,
    val droits: List<Droit>,
    val enseigne: Boolean,
    val dejaVisibles: Set<Module>,
    val eleveMajeur: Boolean = false,
) {
    /** Le droit `action` existe, avec une portée acceptée par `portee`. */
    fun a(action: String, portee: (String) -> Boolean = { true }) = droits.any { it.action == action && portee(it.portee) }

    /** Le droit `action` existe à la portée de l'établissement entier. */
    fun aEtablissement(action: String) = a(action) { it == PORTEE_ETABLISSEMENT }

    companion object {
        const val PORTEE_ETABLISSEMENT = "etablissement"
    }
}

/**
 * Déclaration d'un module : qui le voit. Ce n'est que de l'affichage, le serveur reste seul juge de chaque appel (D-017).
 * Un module est invisible par défaut : toute règle doit nommer le profil ou le droit qui l'ouvre.
 */
interface DeclarationModule {
    val module: Module

    /** Rang dans la barre de navigation (petit = devant) ; `null` : après les modules prioritaires, par ordre d'affichage. */
    val priorite: Int? get() = null

    fun visiblePour(c: ContexteModule): Boolean
}

/** Déclaration à partir d'une règle ; évite une classe par module pour les cas simples. */
fun declarer(module: Module, priorite: Int? = null, visible: (ContexteModule) -> Boolean): DeclarationModule =
    object : DeclarationModule {
        override val module = module
        override val priorite = priorite
        override fun visiblePour(c: ContexteModule) = visible(c)
    }
