import Foundation

/// Famille de profil : sert uniquement à choisir la **source des données** (l'élève lui-même,
/// l'enfant d'une famille, ou les classes du personnel), jamais à décider des écrans du personnel.
public enum Profil: Sendable { case eleve, famille, personnel }

public struct Espace: Equatable, Sendable {
    public let profil: Profil
    public let modules: [Module]
    /// Passkey à enrôler avant tout (D-009).
    public let enrolementRequis: Bool
    /// Le personnel a une portée « mes classes / mes groupes » (cours, appel, cahier de textes).
    public let enseigne: Bool
    /// Droit `discipline.observer` : « Noter un fait » depuis la fiche d'appel (affichage seulement, le serveur juge).
    public let observe: Bool
    /// Droit `punitions.donner` : exclusion de cours et punition depuis la ligne d'appel (affichage seulement, le serveur juge).
    public let punit: Bool
    /// Droit `incidents.declarer` : déclarer un incident depuis la ligne d'appel (affichage seulement).
    public let incident: Bool
    /// Droit `edt.maintenant_lire` : demander dans l'annuaire si un collègue est là (affichage seulement, le serveur juge).
    public let presence: Bool
    /// Droit `internat.appel.valider` : bouton « Valider l'appel » de nuit (affichage seulement).
    public let valideInternat: Bool
    /// Droit `visio.appeler` : bouton « Appeler » d'une conversation entre collègues (affichage seulement, le serveur juge).
    public let appelle: Bool
    /// Droit `discipline.retenues.gerer` sur l'établissement : « Retenues à suivre » (affichage seulement).
    public let suitRetenues: Bool
    /// Onglets visibles (TabView : 4 + « Plus » géré par iOS au-delà de 5).
    public var onglets: [Module] { Array(modules.prefix(4)) }
    public var autres: [Module] { Array(modules.dropFirst(4)) }
    public func contient(_ m: Module) -> Bool { modules.contains(m) }

    public init(profil: Profil, modules: [Module], enrolementRequis: Bool, enseigne: Bool = false, observe: Bool = false, punit: Bool = false, incident: Bool = false, presence: Bool = false, valideInternat: Bool = false, appelle: Bool = false, suitRetenues: Bool = false) {
        self.profil = profil
        self.modules = modules
        self.enrolementRequis = enrolementRequis
        self.enseigne = enseigne
        self.observe = observe
        self.punit = punit
        self.incident = incident
        self.presence = presence
        self.valideInternat = valideInternat
        self.appelle = appelle
        self.suitRetenues = suitRetenues
    }
}

/// Déduit les écrans de `/auth/me` et `/roles/mes-droits`.
///
/// - **Personnel** (tout rôle sauf élève et parent) : écrans calculés **uniquement** à partir des
///   actions et portées renvoyées par le serveur (D-017) ; aucun nom de rôle codé en dur, donc un
///   rôle libre créé par l'établissement obtient les bons écrans.
/// - **Élève et famille** : `droits_effectifs` ne renvoie aucun droit pour eux (lien légal, hors
///   rôles libres) ; seul le type de compte (`/auth/me`) les distingue.
///
/// Affichage seulement : chaque appel reste contrôlé par le serveur (D-003, D-017).
public enum Capacites {
    private static let portéesEnseignant: Set<String> = ["mes_classes", "mes_groupes"]

    public static func espace(me: Me, droits: [Droit]) -> Espace {
        let profil = profilDe(me: me)
        if me.portee == "enrolement" { return Espace(profil: profil, modules: [.profil], enrolementRequis: true) }
        let enseigne = profil == .personnel && droits.contains { portéesEnseignant.contains($0.portee) }
        var visibles: [Module] = []
        // Les déclarations sont jugées dans l'ordre d'affichage ; une règle peut lire celles déjà retenues.
        for d in RegistreModules.declarations.sorted(by: { $0.module.ordre < $1.module.ordre }) {
            if d.visiblePour(ContexteModule(profil: profil, droits: droits, enseigne: enseigne, dejaVisibles: Set(visibles), eleveMajeur: me.eleveMajeur)) {
                visibles.append(d.module)
            }
        }
        // Les actions du quotidien d'abord (priorité déclarée), « Mon compte » toujours en dernier.
        let tries = visibles.filter { $0 != .profil }.enumerated()
            .sorted { (RegistreModules.priorite($0.element) ?? Int.max, $0.offset) < (RegistreModules.priorite($1.element) ?? Int.max, $1.offset) }
            .map(\.element)
        return Espace(profil: profil, modules: tries + visibles.filter { $0 == .profil }, enrolementRequis: false, enseigne: enseigne,
                      observe: profil == .personnel && droits.contains { $0.action == "discipline.observer" },
                      punit: profil == .personnel && droits.contains { $0.action == "punitions.donner" },
                      incident: profil == .personnel && droits.contains { $0.action == "incidents.declarer" },
                      presence: profil == .personnel && droits.contains { $0.action == "edt.maintenant_lire" },
                      valideInternat: profil == .personnel && droits.contains { $0.action == "internat.appel.valider" },
                      appelle: profil == .personnel && droits.contains { $0.action == "visio.appeler" },
                      suitRetenues: profil == .personnel && MesPunitions.voitASuivre(droits))
    }

    /// Élève (compte lié à un élève) ou parent ; tout autre compte est du personnel.
    public static func profilDe(me: Me) -> Profil {
        let role = me.role.lowercased()
        if role == "eleve" || me.eleveId != nil { return .eleve }
        if role == "parent" { return .famille }
        return .personnel
    }
}

/// Bandeaux de sécurité de la coquille (M3 et M5 de MB1), miroir de `Avertissement` (Kotlin).
/// Ils informent sans bloquer : le serveur reste seul juge de la durée de session (MB0, DS2).
public enum Avertissement: String, CaseIterable, Sendable {
    /// Session ouverte sans passkey : le serveur lui donne la durée du web (quelques heures).
    case sessionCourte
    /// Aucun code sur l'appareil : ScolIA ne peut pas se verrouiller (D-011).
    case appareilSansVerrou

    public var titre: String {
        switch self {
        case .sessionCourte: return "Session courte"
        case .appareilSansVerrou: return "iPhone sans code"
        }
    }

    public var texte: String {
        switch self {
        case .sessionCourte:
            return "Vous êtes connecté sans passkey : la session expirera dans quelques heures. Connectez-vous avec une passkey (à créer dans « Mon compte » si besoin) pour rester connecté sur cet iPhone."
        case .appareilSansVerrou:
            return "Cet iPhone n'a pas de code : ScolIA ne peut pas se verrouiller. Activez un code dans Réglages pour protéger les données des élèves."
        }
    }

    public static func pour(_ me: Me, appareilSansVerrou: Bool) -> [Avertissement] {
        var a: [Avertissement] = []
        if me.portee == "complete" && me.assurance != "passkey" { a.append(.sessionCourte) }
        if appareilSansVerrou { a.append(.appareilSansVerrou) }
        return a
    }
}
