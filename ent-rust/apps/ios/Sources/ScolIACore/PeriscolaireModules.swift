import Foundation

/// Les trois modules du périscolaire et des transports (socle 43) dans le registre de modules, miroir de
/// `PeriscolaireModules.kt` : l'appel d'une activité, « qui monte à quel arrêt » (personnel), les activités de
/// l'enfant (famille). Le reste reste sur le web (D-003).
public extension Module {
    static let periscolaire = Module(id: "periscolaire", titre: "Activités", ordre: 122, symbole: "figure.run")
    static let transport = Module(id: "transport", titre: "Transports", ordre: 123, symbole: "bus")
    static let activitesEnfant = Module(id: "activitesEnfant", titre: "Activités de l'enfant", ordre: 124, symbole: "figure.run")
}

public enum PeriscolaireModules {
    public static let declarationActivites = DeclarationModule(.periscolaire) { c in
        c.profil == .personnel && (c.a("periscolaire.lire") || c.a("periscolaire.gerer"))
    }

    public static let declarationTransport = DeclarationModule(.transport) { c in
        c.profil == .personnel && (c.a("transport.lire") || c.a("transport.gerer"))
    }

    public static let declarationActivitesEnfant = DeclarationModule(.activitesEnfant) { c in
        c.profil == .famille
    }
}
