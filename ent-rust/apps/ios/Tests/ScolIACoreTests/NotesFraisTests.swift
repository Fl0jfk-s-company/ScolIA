import XCTest
@testable import ScolIACore

/// Notes de frais mobile (socle 48, CG6b ; CG-M1) : miroir de `NotesFraisTest.kt`.
final class NotesFraisTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    private let note = #"{"id":"n1","numero":"NF-2026-00001","agent_user_id":"u","objet":"Colloque","etat":"brouillon","total_ht_centimes":2000,"total_tva_centimes":400,"total_ttc_centimes":2400,"nb_lignes":1,"cree_le":"2026-12-05T08:00:00Z"}"#

    private var detail: String {
        #"{"note":\#(note),"lignes":[{"id":"l1","ordre":1,"date_depense":"2026-12-05","nature":"repas","libelle":"Déjeuner","montant_ht_centimes":2000,"tva_bp":2000,"montant_tva_centimes":400,"montant_ttc_centimes":2400,"compte_numero":"625600","justificatif_objet_id":"o1"}],"decisions":[],"alertes":[]}"#
    }

    func testLeDepotDuJustificatifPartEnBase64EtRendLIdentifiant() async throws {
        let s = FauxServeur([
            "POST /comptabilite/notes-frais/justificatifs": (201, #"{"objet_id":"o1","nom":"ticket.jpg","mime":"image/jpeg","taille_octets":3}"#),
            "POST /comptabilite/notes-frais": (201, detail),
            "POST /comptabilite/notes-frais/n1/soumettre": (200, detail),
            "GET /comptabilite/notes-frais/n1/lignes/l1/justificatif/lien": (200, #"{"url":"/objets/x?sig=1","expires_at":1}"#),
        ])
        let c = client(s)
        let r = try await c.deposerJustificatif(nom: "ticket.jpg", octets: Data([1, 2, 3]), cle: "k1")
        XCTAssertEqual(r.objetId, "o1")
        XCTAssertTrue(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8)?.contains(#""contenu_base64":"AQID""#) == true)
        let corps = try XCTUnwrap(NotesFrais.corps(objet: "Colloque", date: "2026-12-05", nature: "repas", libelle: "Déjeuner", montantTtc: "24,00", tva: "20", justificatifId: r.objetId, aujourdhui: "2026-12-19"))
        let d = try await c.creerNoteFrais(corps, cle: "k2")
        let envoye = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(envoye.contains(#""justificatif_objet_id":"o1""#))
        XCTAssertTrue(envoye.contains(#""tva_bp":2000"#))
        XCTAssertTrue(NotesFrais.justificatifsComplets(d))
        let sou = try await c.soumettreNoteFrais("n1", cle: "k3")
        XCTAssertEqual(sou.note.id, "n1")
        let lien = try await c.lienJustificatif(note: "n1", ligne: "l1")
        XCTAssertEqual(lien.url, "/objets/x?sig=1")
    }

    func testLaSaisieEstValideeAvantEnvoi() {
        func corps(_ montant: String = "24", _ date: String = "2026-12-05", _ just: String? = "o1", _ nature: String = "repas") -> CreerNoteFraisBody? {
            NotesFrais.corps(objet: "Objet", date: date, nature: nature, libelle: "Libellé", montantTtc: montant, tva: "", justificatifId: just, aujourdhui: "2026-12-19")
        }
        XCTAssertNotNil(corps())
        XCTAssertNil(corps("0"))
        XCTAssertNil(corps("12,345"))
        XCTAssertNil(corps("24", "2027-01-01"))
        XCTAssertNil(corps("24", "2026-12-05", nil))
        XCTAssertNil(corps("24", "2026-12-05", "o1", "kilometrique"))
        XCTAssertEqual(NotesFrais.centimes("12,5"), 1250)
        XCTAssertEqual(NotesFrais.euros(1250), "12,50 €")
        XCTAssertEqual(NotesFrais.tvaBp("5,5"), 550)
        XCTAssertEqual(NotesFrais.tvaBp(""), 0)
        XCTAssertNil(NotesFrais.tvaBp("abc"))
    }

    func testLesPhotosSontReduitesSansAgrandissement() {
        XCTAssertTrue(NotesFrais.dimensionsReduites(largeur: 4000, hauteur: 3000) == (2000, 1500))
        XCTAssertTrue(NotesFrais.dimensionsReduites(largeur: 3000, hauteur: 4000) == (1500, 2000))
        XCTAssertTrue(NotesFrais.dimensionsReduites(largeur: 800, hauteur: 600) == (800, 600))
        XCTAssertTrue(NotesFrais.envoyable(octets: 1))
        XCTAssertFalse(NotesFrais.envoyable(octets: 0))
        XCTAssertFalse(NotesFrais.envoyable(octets: NotesFrais.maxOctets + 1))
        XCTAssertEqual(NotesFrais.nomJustificatif(horodatage: "1", extension: "JPG"), "ticket-1.jpg")
        XCTAssertEqual(NotesFrais.nomJustificatif(horodatage: "1", extension: "../"), "ticket-1.jpg")
    }

    func testLAdresseDuJustificatifPeutEtreRelative() {
        XCTAssertEqual(NotesFrais.adresseAbsolue(base: "https://x.fr/", url: "/objets/a?s=1"), "https://x.fr/objets/a?s=1")
        XCTAssertEqual(NotesFrais.adresseAbsolue(base: "https://x.fr", url: "https://s3.fr/a"), "https://s3.fr/a")
    }

    func testLesNotesSeMontrentSelonLesDroits() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "achats.demander", portee: "etablissement")])
        XCTAssertTrue(prof.contient(.notesFrais))
        let direction = Capacites.espace(me: me("direction"), droits: [Droit(action: "achats.valider", portee: "etablissement")])
        XCTAssertTrue(direction.contient(.notesFrais))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.notesFrais))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.notesFrais))
    }

    func testLesNotesAAgirPassentEnPremier() {
        func n(_ id: String, _ etat: String) -> NoteFrais { NoteFrais(id: id, numero: id, objet: "o", etat: etat) }
        XCTAssertEqual(NotesFrais.ordonner([n("a", "brouillon"), n("b", "a_completer"), n("c", "payee")]).map(\.id), ["b", "a", "c"])
        XCTAssertTrue(NotesFrais.soumettable(n("a", "brouillon")))
        XCTAssertFalse(NotesFrais.soumettable(n("a", "soumise")))
        XCTAssertTrue(NotesFrais.decidable(n("a", "soumise")))
    }

    private var detailMixte: String {
        #"{"note":\#(note),"lignes":[{"id":"l1","ordre":1,"date_depense":"2026-12-05","nature":"repas","libelle":"Déjeuner","montant_ht_centimes":2000,"tva_bp":2000,"montant_tva_centimes":400,"montant_ttc_centimes":2400,"compte_numero":"625600","justificatif_objet_id":"o1"},{"id":"l2","ordre":2,"date_depense":"2026-12-05","nature":"transport","libelle":"Train","montant_ht_centimes":4000,"tva_bp":1000,"montant_tva_centimes":400,"montant_ttc_centimes":4400,"compte_numero":"625100"},{"id":"l3","ordre":3,"date_depense":"2026-12-06","nature":"kilometrique","libelle":"Visite","montant_ht_centimes":5000,"tva_bp":0,"montant_tva_centimes":0,"montant_ttc_centimes":5000,"compte_numero":"625100","trajet":"Rouen - Caen","distance_km":120,"cv_fiscaux":5,"cumul_avant_km":0}],"decisions":[],"alertes":[]}"#
    }

    func testUneNotePeutPorterPlusieursDepensesEtUnTrajet() async throws {
        let s = FauxServeur(["POST /comptabilite/notes-frais": (201, detailMixte)])
        let depense = try XCTUnwrap(NotesFrais.ligneDepense(date: "2026-12-05", nature: "repas", libelle: "Déjeuner", montantTtc: "24", tva: "20", justificatifId: "o1", aujourdhui: "2026-12-19"))
        let trajet = try XCTUnwrap(NotesFrais.ligneTrajet(date: "2026-12-06", libelle: "Visite", trajet: "Rouen - Caen", distanceKm: "120", cvFiscaux: "5", aujourdhui: "2026-12-19"))
        let corps = try XCTUnwrap(NotesFrais.note(objet: "Mission", lignes: [depense, trajet]))
        let d = try await client(s).creerNoteFrais(corps, cle: "k1")
        let envoye = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(envoye.contains(#""distance_km":120"#))
        XCTAssertTrue(envoye.contains(#""cv_fiscaux":5"#))
        XCTAssertTrue(envoye.contains(#""nature":"kilometrique""#))
        // Un trajet n'envoie ni montant ni pièce : le barème décide.
        XCTAssertFalse((envoye.components(separatedBy: "kilometrique").last ?? "").contains("montant_ttc_centimes"))
        XCTAssertEqual(d.lignes.count, 3)
        XCTAssertEqual(d.lignes[2].distanceKm, 120)
        XCTAssertEqual(NotesFrais.totalDepenses(corps.lignes), 2400)
        XCTAssertFalse(NotesFrais.justificatifsComplets(d))
        XCTAssertTrue(NotesFrais.ligne(d.lignes[2]).contains("120 km, 5 CV"))
        XCTAssertFalse(NotesFrais.ligne(d.lignes[2]).contains("justificatif"))
    }

    func testLeTrajetEstValideAvantEnvoi() {
        func t(date: String = "2026-12-06", lib: String = "Visite", trajet: String = "Rouen - Caen", km: String = "120", cv: String = "5") -> LigneNoteFraisBody? {
            NotesFrais.ligneTrajet(date: date, libelle: lib, trajet: trajet, distanceKm: km, cvFiscaux: cv, aujourdhui: "2026-12-19")
        }
        XCTAssertNotNil(t())
        XCTAssertNil(t(km: "0"))
        XCTAssertNil(t(km: "5001"))
        XCTAssertNil(t(km: "12,5"))
        XCTAssertNil(t(cv: "0"))
        XCTAssertNil(t(cv: "51"))
        XCTAssertNil(t(trajet: " "))
        XCTAssertNil(t(date: "2027-01-01"))
        XCTAssertNil(t(lib: ""))
        XCTAssertNil(NotesFrais.note(objet: "Objet", lignes: []))
        XCTAssertNil(NotesFrais.note(objet: " ", lignes: [t()!]))
        // Corriger la date ou la puissance après une coupure est un autre envoi ; le même contenu garde sa clé.
        func cle(_ l: LigneNoteFraisBody?) -> String { NotesFrais.intentionModifier("n1", [l!]) }
        XCTAssertEqual(cle(t()), cle(t()))
        XCTAssertEqual(Set([cle(t()), cle(t(date: "2026-12-07")), cle(t(cv: "6"))]).count, 3)
    }

    func testLaPieceSeJointALaBonneLigneDUneNoteOuverte() async throws {
        let s = FauxServeur(["PUT /comptabilite/notes-frais/n1": (200, detailMixte)])
        let c = client(s)
        let d = try c.decoder(Data(detailMixte.utf8)) as NoteFraisDetail
        XCTAssertTrue(NotesFrais.piecePossible(d.note, d.lignes[1]))
        XCTAssertFalse(NotesFrais.piecePossible(d.note, d.lignes[0]))
        XCTAssertFalse(NotesFrais.piecePossible(d.note, d.lignes[2]))
        let soumise = NoteFrais(id: "n1", numero: "n", objet: "o", etat: "soumise")
        XCTAssertFalse(NotesFrais.piecePossible(soumise, d.lignes[1]))
        let lignes = NotesFrais.avecPiece(d.lignes, ligneId: "l2", objetId: "o2")
        XCTAssertEqual(lignes.map(\.justificatifObjetId), ["o1", "o2", nil])
        XCTAssertEqual(lignes[1].montantTtcCentimes, 4400)
        XCTAssertEqual(lignes[1].tvaBp, 1000)
        XCTAssertNil(lignes[2].montantTtcCentimes)
        XCTAssertEqual(lignes[2].distanceKm, 120)
        // La pièce jointe à un trajet sur le web n'est pas effacée par le remplacement des lignes.
        let peage = LigneNoteFrais(id: "l9", dateDepense: "2026-12-06", nature: "kilometrique", libelle: "Visite", justificatifObjetId: "o9", trajet: "Rouen - Caen", distanceKm: 120, cvFiscaux: 5)
        XCTAssertEqual(NotesFrais.lignesEnCorps([peage]).first?.justificatifObjetId, "o9")
        _ = try await c.modifierNoteFrais("n1", lignes: lignes, cle: "k9")
        let envoye = try XCTUnwrap(s.recues.last)
        XCTAssertEqual(envoye.methode, "PUT")
        XCTAssertTrue(String(data: envoye.corps ?? Data(), encoding: .utf8)?.contains(#""justificatif_objet_id":"o2""#) == true)
        let neuve = try XCTUnwrap(NotesFrais.ligneDepense(date: "2026-12-05", nature: "autre", libelle: "Colle", montantTtc: "3", tva: "", justificatifId: "o3", aujourdhui: "2026-12-19"))
        XCTAssertEqual(NotesFrais.avecLigne(d.lignes, neuve)?.count, 4)
    }

    func testLEstimationDuTrajetPasseParLeBaremeDuServeur() async throws {
        let s = FauxServeur(["GET /comptabilite/notes-frais/bareme/estimer?date=2026-12-06&distance_km=120&cv_fiscaux=5":
                                (200, #"{"annee":2026,"distance_km":120,"cv_fiscaux":5,"cumul_avant_km":300,"indemnite_centimes":6000}"#)])
        let e = try await client(s).estimerKm(date: "2026-12-06", distanceKm: 120, cvFiscaux: 5)
        XCTAssertEqual(e.indemniteCentimes, 6000)
        XCTAssertEqual(e.cumulAvantKm, 300)
    }
}
