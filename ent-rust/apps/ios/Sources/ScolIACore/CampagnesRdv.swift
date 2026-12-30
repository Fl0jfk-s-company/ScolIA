import Foundation

// MARK: Campagnes de rendez-vous, côté famille (socle 19, AG5). Miroir de `CampagnesRdv.kt`.

public struct CampagneOuverte: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let dureeMin: Int
    public let fermetureLe: String?
}

public struct CreneauCampagne: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let hoteUserId: String
    public let hoteNom: String?
    public let salleLibelle: String?
    public let modalite: String
    public let debut: String
    public let fin: String
    public let libre: Bool
    public let dejaReserveRdvId: String?
}

/// Un rendez-vous de campagne à venir de la personne qui reçoit (« ma soirée »).
public struct LigneSoiree: Decodable, Equatable, Sendable {
    public let campagne: String
    public let eleveNom: String?
    public let salle: String?
    public let modalite: String
    public let debut: String
}

/// Les créneaux d'un hôte dans une campagne.
public struct HoteCampagne: Equatable, Identifiable, Sendable {
    public let hoteUserId: String
    public let nom: String
    public let creneaux: [CreneauCampagne]
    public var id: String { hoteUserId }
    /// L'enfant a déjà un rendez-vous avec cet hôte.
    public var pris: Bool { creneaux.contains { $0.dejaReserveRdvId != nil } }
    /// Créneaux à proposer : aucun si le rendez-vous est déjà pris.
    public var reservables: [CreneauCampagne] { pris ? [] : creneaux.filter(\.libre) }
    /// Liste d'attente : seulement quand tout est complet et rien n'est pris.
    public var attentePossible: Bool { !pris && !creneaux.contains(where: \.libre) }
}

public enum CampagnesRdv {
    /// Regroupés par hôte, dans l'ordre reçu du serveur.
    public static func parHote(_ l: [CreneauCampagne]) -> [HoteCampagne] {
        var ordre: [String] = []
        var groupes: [String: [CreneauCampagne]] = [:]
        for c in l {
            if groupes[c.hoteUserId] == nil { ordre.append(c.hoteUserId) }
            groupes[c.hoteUserId, default: []].append(c)
        }
        return ordre.map { HoteCampagne(hoteUserId: $0, nom: groupes[$0]?.first?.hoteNom ?? "", creneaux: groupes[$0] ?? []) }
    }

    public static func libelleCreneau(_ c: CreneauCampagne) -> String {
        [MesRendezVous.moment(c.debut), MesRendezVous.libelleModalite(c.modalite), c.salleLibelle]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func libelleSoiree(_ l: LigneSoiree) -> String {
        [MesRendezVous.moment(l.debut), l.eleveNom.flatMap { $0.isEmpty ? nil : $0 },
         MesRendezVous.libelleModalite(l.modalite), l.salle]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func resume(_ c: CampagneOuverte) -> String {
        ["Créneaux de \(c.dureeMin) min", c.fermetureLe.map { "réservations jusqu'au \(MesRendezVous.moment($0))" }]
            .compactMap { $0 }.joined(separator: " · ")
    }
}

public extension ApiClient {
    func campagnesOuvertes(_ eleveId: String) async throws -> [CampagneOuverte] {
        try await get("/agenda/campagnes-ouvertes?eleve_id=\(q(eleveId))")
    }

    func maSoiree() async throws -> [LigneSoiree] {
        try await get("/agenda/campagnes-ma-soiree")
    }

    func creneauxCampagne(_ campagneId: String, eleveId: String) async throws -> [CreneauCampagne] {
        try await get("/agenda/campagnes/\(seg(campagneId))/creneaux?eleve_id=\(q(eleveId))")
    }

    func reserverCreneauCampagne(_ creneauId: String, eleveId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/campagne-creneaux/\(seg(creneauId))/reserver",
                              corps: try Self.encodeur.encode(["eleve_id": eleveId]), cle: cle)
    }

    func inscrireAttenteCampagne(_ campagneId: String, hoteUserId: String, eleveId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/agenda/campagnes/\(seg(campagneId))/attente",
                              corps: try Self.encodeur.encode(["hote_user_id": hoteUserId, "eleve_id": eleveId]), cle: cle)
    }
}
