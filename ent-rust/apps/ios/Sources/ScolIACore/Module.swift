import Foundation

/// Écran de l'appli quotidienne (D-003). Un module est un **identifiant** (et non une énumération fermée) : en ajouter
/// un se fait dans un fichier neuf (sa `DeclarationModule`) plus une ligne alphabétique de `RegistreModules`.
/// Miroir de `Module` (Kotlin) : `ordre` est identique, il sert d'empreinte aux tests de caractérisation.
public struct Module: Hashable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    /// Ordre d'affichage par défaut (croissant, pas de 10 pour laisser de la place).
    public let ordre: Int
    /// Symbole SF Symbols.
    public let symbole: String

    public init(id: String, titre: String, ordre: Int, symbole: String) {
        self.id = id; self.titre = titre; self.ordre = ordre; self.symbole = symbole
    }

    public static let accueil = Module(id: "accueil", titre: "Accueil", ordre: 10, symbole: "house")
    public static let appel = Module(id: "appel", titre: "Appel", ordre: 20, symbole: "checklist")
    public static let vieScolaire = Module(id: "vieScolaire", titre: "Vie scolaire", ordre: 30, symbole: "exclamationmark.triangle")
    public static let absences = Module(id: "absences", titre: "Absences", ordre: 40, symbole: "calendar.badge.exclamationmark")
    public static let notes = Module(id: "notes", titre: "Notes", ordre: 50, symbole: "star")
    public static let saisieNotes = Module(id: "saisieNotes", titre: "Saisir des notes", ordre: 60, symbole: "square.and.pencil")
    public static let agenda = Module(id: "agenda", titre: "Cahier de textes", ordre: 70, symbole: "book")
    public static let edt = Module(id: "edt", titre: "Emploi du temps", ordre: 80, symbole: "calendar")
    public static let messagerie = Module(id: "messagerie", titre: "Messages", ordre: 90, symbole: "envelope")
    public static let formulaires = Module(id: "formulaires", titre: "Formulaires", ordre: 100, symbole: "doc.text")
    public static let autorisations = Module(id: "autorisations", titre: "Autorisations", ordre: 105, symbole: "checkmark.seal")
    public static let signaler = Module(id: "signaler", titre: "Signaler un incident", ordre: 110, symbole: "lock.shield")
    public static let materiel = Module(id: "materiel", titre: "Matériel", ordre: 120, symbole: "wrench.and.screwdriver")
    public static let aesh = Module(id: "aesh", titre: "Mes élèves", ordre: 130, symbole: "person.2")
    public static let mesAmenagements = Module(id: "mesAmenagements", titre: "Mes aménagements", ordre: 140, symbole: "checkmark.shield")
    public static let elevesAmenages = Module(id: "elevesAmenages", titre: "Élèves à aménagement", ordre: 150, symbole: "person.badge.shield.checkmark")
    public static let mesConvocations = Module(id: "mesConvocations", titre: "Convocations", ordre: 160, symbole: "calendar.badge.clock")
    public static let eleves = Module(id: "eleves", titre: "Élèves", ordre: 170, symbole: "magnifyingglass")
    public static let mesClasses = Module(id: "mesClasses", titre: "Mes classes", ordre: 180, symbole: "list.bullet.rectangle")
    public static let profil = Module(id: "profil", titre: "Mon compte", ordre: 10_000, symbole: "person.crop.circle")
}

/// Ce que sait une règle de visibilité : le profil, les droits du serveur, la portée enseignante et les modules déjà retenus.
public struct ContexteModule: Sendable {
    public let profil: Profil
    public let droits: [Droit]
    public let enseigne: Bool
    public let dejaVisibles: Set<Module>
    public let eleveMajeur: Bool

    public init(profil: Profil, droits: [Droit], enseigne: Bool, dejaVisibles: Set<Module>, eleveMajeur: Bool = false) {
        self.profil = profil; self.droits = droits; self.enseigne = enseigne; self.dejaVisibles = dejaVisibles
        self.eleveMajeur = eleveMajeur
    }

    /// Le droit `action` existe, avec une portée acceptée par `portee`.
    public func a(_ action: String, _ portee: (String) -> Bool = { _ in true }) -> Bool {
        droits.contains { $0.action == action && portee($0.portee) }
    }

    /// Le droit `action` existe à la portée de l'établissement entier.
    public func aEtablissement(_ action: String) -> Bool { a(action) { $0 == "etablissement" } }
}

/// Déclaration d'un module : qui le voit. Affichage seulement, le serveur reste seul juge de chaque appel (D-017).
/// Un module est invisible par défaut : toute règle doit nommer le profil ou le droit qui l'ouvre.
public struct DeclarationModule: Sendable {
    public let module: Module
    /// Rang dans la barre de navigation (petit = devant) ; `nil` : après les modules prioritaires, par ordre d'affichage.
    public let priorite: Int?
    public let visiblePour: @Sendable (ContexteModule) -> Bool

    public init(_ module: Module, priorite: Int? = nil, visible: @escaping @Sendable (ContexteModule) -> Bool) {
        self.module = module; self.priorite = priorite; self.visiblePour = visible
    }
}
