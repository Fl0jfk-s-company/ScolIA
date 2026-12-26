import Foundation

// Écrire à l'établissement, côté famille et élève (socle 16, lot M3 ; R-M26), miroir de `EcrireEtablissement.kt`.
// Routes `GET /messagerie/eleves/{id}/boites` et `POST /messagerie/boites/{id}/fils`. Une famille ou un élève écrit à un service,
// jamais à une personne ; le serveur recalcule la matrice « qui peut écrire à qui » à l'envoi. Jamais en cache hors ligne.

public struct HoraireBoite: Decodable, Equatable, Sendable {
    public let jourIso: Int
    public let debut: String
    public let fin: String
    public init(jourIso: Int, debut: String = "", fin: String = "") { self.jourIso = jourIso; self.debut = debut; self.fin = fin }
}

public struct BoiteAccueil: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { boiteId }
    public let boiteId: String
    public let libelle: String
    public let delaiViseJours: Int
    public let messageAccueil: String?
    public let ouverteMaintenant: Bool
    public let horaires: [HoraireBoite]
    public let bandeauUrgence: String

    enum CodingKeys: String, CodingKey { case boiteId, libelle, delaiViseJours, messageAccueil, ouverteMaintenant, horaires, bandeauUrgence }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        boiteId = try c.decode(String.self, forKey: .boiteId)
        libelle = try c.decode(String.self, forKey: .libelle)
        delaiViseJours = try c.decodeIfPresent(Int.self, forKey: .delaiViseJours) ?? 0
        messageAccueil = try c.decodeIfPresent(String.self, forKey: .messageAccueil)
        ouverteMaintenant = try c.decodeIfPresent(Bool.self, forKey: .ouverteMaintenant) ?? true
        horaires = try c.decodeIfPresent([HoraireBoite].self, forKey: .horaires) ?? []
        bandeauUrgence = try c.decodeIfPresent(String.self, forKey: .bandeauUrgence) ?? ""
    }

    public init(boiteId: String, libelle: String, delaiViseJours: Int = 0, messageAccueil: String? = nil, ouverteMaintenant: Bool = true,
                horaires: [HoraireBoite] = [], bandeauUrgence: String = "") {
        self.boiteId = boiteId; self.libelle = libelle; self.delaiViseJours = delaiViseJours; self.messageAccueil = messageAccueil
        self.ouverteMaintenant = ouverteMaintenant; self.horaires = horaires; self.bandeauUrgence = bandeauUrgence
    }
}

public struct OuvertureBoite: Decodable, Equatable, Sendable {
    public let filId: String
    public let reponseAuto: String?
    public let urgence: Bool

    enum CodingKeys: String, CodingKey { case filId, reponseAuto, urgence }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        filId = try c.decode(String.self, forKey: .filId)
        reponseAuto = try c.decodeIfPresent(String.self, forKey: .reponseAuto)
        urgence = try c.decodeIfPresent(Bool.self, forKey: .urgence) ?? false
    }

    public init(filId: String, reponseAuto: String? = nil, urgence: Bool = false) { self.filId = filId; self.reponseAuto = reponseAuto; self.urgence = urgence }
}

public struct NouveauMessageBoite: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let sujet: String
    public let corps: String
}

public extension ApiClient {
    func boitesEcrivables(_ eleveId: String) async throws -> [BoiteAccueil] { try await get("/messagerie/eleves/\(seg(eleveId))/boites") }

    func ecrireABoite(_ boiteId: String, _ corps: NouveauMessageBoite, cle: String? = nil) async throws -> OuvertureBoite {
        try decoder(try await envoyer("POST", "/messagerie/boites/\(seg(boiteId))/fils", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

public extension Module {
    static let ecrireEtablissement = Module(id: "ecrireEtablissement", titre: "Écrire à l'établissement", ordre: 161, symbole: "square.and.pencil")
}

public enum EcrireEtablissement {
    /// Famille et élève ; le serveur ne propose que les services joignables pour cet élève.
    public static let declaration = DeclarationModule(.ecrireEtablissement) { $0.profil == .famille || $0.profil == .eleve }

    public static let maxSujet = 200
    public static let maxMessage = 20_000
    public static let aucuneBoite = "Aucun service ne peut recevoir de message pour le moment. Contactez l'établissement par un autre moyen."
    public static let envoye = "Message envoyé."
    public static let messageCoupure = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier (il ne sera pas envoyé deux fois) ou vérifiez dans vos messages."
    public static let refus = "Vous ne pouvez pas écrire à ce service pour cet élève."

    public static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func erreur(sujet: String, message: String) -> String? {
        let s = net(sujet)
        if s.isEmpty { return "Donnez un objet à votre message." }
        if s.unicodeScalars.count > maxSujet { return "Objet de \(maxSujet) caractères au plus." }
        let m = net(message)
        if m.isEmpty { return "Écrivez votre message." }
        if m.unicodeScalars.count > maxMessage { return "Message de \(maxMessage) caractères au plus." }
        return nil
    }

    public static func corps(eleveId: String, sujet: String, message: String) -> NouveauMessageBoite {
        NouveauMessageBoite(eleveId: eleveId, sujet: net(sujet), corps: net(message))
    }

    static let jours = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    static func heure(_ t: String) -> String { t.count >= 5 ? String(t.prefix(5)).replacingOccurrences(of: ":", with: "h") : t }

    /// « lundi 08h00–17h00 » ; jour inconnu rendu tel quel.
    public static func horaire(_ h: HoraireBoite) -> String {
        let j = (1...7).contains(h.jourIso) ? jours[h.jourIso - 1] : "jour \(h.jourIso)"
        return "\(j) \(heure(h.debut))–\(heure(h.fin))"
    }

    public static func detail(_ b: BoiteAccueil) -> String {
        var l: [String] = []
        if b.delaiViseJours > 0 { l.append("réponse visée sous \(b.delaiViseJours) jour\(b.delaiViseJours > 1 ? "s" : "")") }
        if !b.ouverteMaintenant { l.append("fermé en ce moment") }
        return l.joined(separator: " · ")
    }

    public static func libelleEnvoye(_ r: OuvertureBoite) -> String {
        if let a = r.reponseAuto, !a.trimmingCharacters(in: .whitespaces).isEmpty { return envoye + " " + a }
        return envoye
    }

    /// Par libellé ; ordre stable.
    public static func trier(_ l: [BoiteAccueil]) -> [BoiteAccueil] {
        l.sorted { a, b in
            let x = a.libelle.lowercased(), y = b.libelle.lowercased()
            return x != y ? x < y : a.boiteId < b.boiteId
        }
    }

    /// Même texte, même service, même élève : même clé ; un texte modifié est une autre intention.
    public static func intention(_ boiteId: String, _ c: NouveauMessageBoite) -> String {
        "ecrire-etablissement:\(boiteId):\(c.eleveId):\(c.sujet)\u{1F}\(c.corps)"
    }

    public static func famille(_ boiteId: String, _ eleveId: String) -> String { "ecrire-etablissement:\(boiteId):\(eleveId):" }
}
