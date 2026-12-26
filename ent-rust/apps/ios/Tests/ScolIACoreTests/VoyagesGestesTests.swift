import XCTest
@testable import ScolIACore

/// Voyages (socle 42) : fil, carte d'assistance, espace famille, signatures et relance.
final class VoyagesGestesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func objet(_ r: RequeteHttp) throws -> [String: Any] {
        try XCTUnwrap(try JSONSerialization.jsonObject(with: try XCTUnwrap(r.corps)) as? [String: Any])
    }

    let photo = PhotoBrouillon(nom: "a.jpg", octets: Data([0xFF, 0xD8, 0xFF]))

    func testLaDeclarationNeValeQuePourLaPhotoEnCours() {
        var b = BrouillonPublication()
        XCTAssertNotNil(b.probleme)
        b.changerPhoto(photo)
        XCTAssertNotNil(b.probleme, "ni élève coché ni déclaration")
        XCTAssertNil(b.corps)
        b.aucunEleveIdentifiable = true
        b.eleves = ["e1"]
        XCTAssertNil(b.probleme)
        XCTAssertEqual(b.corps?.photos.first?.eleves, [], "déclarée sans élève : aucune coche envoyée")
        b.changerPhoto(photo)
        XCTAssertFalse(b.aucunEleveIdentifiable)
        XCTAssertTrue(b.eleves.isEmpty)
        b.eleves = ["e2", "e1"]
        b.texte = "Au musée."
        XCTAssertEqual(b.corps?.photos.first?.eleves, ["e1", "e2"])
        b.apresPublication()
        XCTAssertNil(b.photo)
        XCTAssertTrue(b.eleves.isEmpty)
        XCTAssertFalse(b.aucunEleveIdentifiable)
        XCTAssertEqual(b.texte, "")
    }

    func testUnPointDeSituationNePortePasDePhoto() {
        var b = BrouillonPublication()
        b.changerPhoto(photo)
        b.changerNature("arrivee")
        XCTAssertNil(b.photo)
        b.texte = String(repeating: "a", count: 301)
        XCTAssertNotNil(b.probleme)
        b.texte = "Bien arrivés."
        XCTAssertEqual(b.corps?.type, "point_de_situation")
        XCTAssertEqual(b.corps?.naturePoint, "arrivee")
    }

    func testPublierEnvoieLeContratDuServeur() async throws {
        let s = FauxServeur(["POST /voyages/s1/journal/publications": (201, """
        {"id":"j1","type":"message","nature_point":null,"texte":"Au musée.","publiee_le":"2027-03-10T15:00:00.123456Z","retiree":false,"photos":[],"photos_masquees":1}
        """)])
        var b = BrouillonPublication()
        b.texte = "Au musée."
        b.changerPhoto(photo)
        b.aucunEleveIdentifiable = true
        let p = try await client(s).publierFilVoyage("s1", try XCTUnwrap(b.corps))
        XCTAssertEqual(VoyagesGestes.titrePublication(p), "Message · 10/03/2027 à 16:00", "heure de Paris")
        XCTAssertNotNil(VoyagesGestes.libelleMasquees(p))
        let o = try objet(s.recues[0])
        XCTAssertEqual(o["type"] as? String, "message")
        XCTAssertEqual(o["aucun_eleve_identifiable"] as? Bool, true)
        let photos = try XCTUnwrap(o["photos"] as? [[String: Any]])
        XCTAssertEqual(photos[0]["base64"] as? String, "/9j/")
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "cle-neuve")
    }

    func testFilParticipantsEtCarte() async throws {
        let s = FauxServeur([
            "GET /voyages/s1/journal/publications": (200, #"{"actif":true,"ferme_le":null,"delegues":[],"publications":[],"liens_actifs":0,"peut_publier":true}"#),
            "GET /voyages/s1/participants": (200, """
            [{"id":"p1","eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"2A","etat":"inscrit","en_attente_direction":false},
             {"id":"p2","eleve_id":"e2","nom":"Martin","prenom":"Tom","classe":null,"etat":"desiste","en_attente_direction":false}]
            """),
            "GET /voyages/s1/carte-assistance": (200, #"{"nom":"carte.pdf","peut_deposer":false}"#),
            "PUT /voyages/s1/carte-assistance": (200, #"{"nom":"carte.pdf","peut_deposer":true}"#),
        ])
        let c = client(s)
        let fil = try await c.filVoyage("s1")
        XCTAssertTrue(fil.actif)
        let participants = try await c.participantsVoyage("s1")
        XCTAssertEqual(VoyagesGestes.marquables(participants).map(\.eleveId), ["e1"])
        let carte = try await c.carteAssistanceVoyage("s1")
        XCTAssertFalse(carte.peutDeposer)
        let f = try XCTUnwrap(FichierVoyage(nom: "../carte", octets: Data("%PDF-1.7".utf8)))
        XCTAssertEqual(f.nom, "..carte.pdf")
        _ = try await c.deposerCarteAssistanceVoyage("s1", f)
        let o = try objet(try XCTUnwrap(s.recues.last))
        XCTAssertEqual(o["mime_type"] as? String, "application/pdf")
        XCTAssertNotNil(o["contenu_base64"])
        XCTAssertNil(FichierVoyage(nom: "a.txt", octets: Data("bonjour".utf8)))
        XCTAssertNil(FichierVoyage(nom: "vide.pdf", octets: Data()))
    }

    func testEspaceFamilleDecodeEtRepond() async throws {
        let s = FauxServeur([
            "GET /voyages-familles/s1": (200, """
            {"sortie_id":"s1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","lieu":"Londres","point_rendez_vous":null,
             "consignes_transport":null,"prix_centimes":25000,"paiement_modalites":null,"etapes":[{"debut":"2027-03-11T09:00:00Z","lieu":"Musée"}],
             "info":{"programme":"Visites","valise":null,"argent_prevoir":"20 €","demander_panier":true,"demander_telephone":true},
             "pieces":[{"id":"d1","libelle":"Passeport","consigne":null,"date_limite":"2027-02-01"}],
             "enfants":[{"participant_id":"p1","prenom":"Léa","peut_repondre":true,"panier":null,"telephone":null,
                         "depots":[{"id":"x","piece_id":"d1","nom":null,"depose_le":"2027-01-02T10:00:00Z"}]}],
             "reponses_ouvertes":true}
            """),
            "PUT /voyages-familles/s1/enfants/p1/reponse": (204, ""),
            "PUT /voyages-familles/s1/enfants/p1/pieces/d1": (204, ""),
        ])
        let c = client(s)
        let p = try await c.pageSortieFamille("s1")
        XCTAssertEqual(p.info.argentPrevoir, "20 €")
        XCTAssertEqual(p.enfants[0].depots[0].pieceId, "d1")
        try await c.choisirPanierSortie("s1", participant: "p1", panier: "famille")
        XCTAssertEqual(try objet(try XCTUnwrap(s.recues.last))["panier"] as? String, "famille")
        try await c.donnerTelephoneSortie("s1", participant: "p1", telephone: "")
        let tel = try objet(try XCTUnwrap(s.recues.last))
        XCTAssertEqual(tel["telephone"] as? String, "")
        XCTAssertNil(tel["panier"])
        try await c.deposerPieceSortie("s1", participant: "p1", piece: "d1",
                                       try XCTUnwrap(FichierVoyage(nom: "p.jpeg", octets: photo.octets)))
        XCTAssertEqual(try objet(try XCTUnwrap(s.recues.last))["nom"] as? String, "p.jpeg")
        XCTAssertTrue(VoyagesGestes.telephoneRecevable("+33 (0)6.12.34.56.78"))
        XCTAssertFalse(VoyagesGestes.telephoneRecevable("06 12"))
        XCTAssertFalse(VoyagesGestes.telephoneRecevable("abcdefgh"))
    }

    func testSuiviFiltreEtRelanceConfirmee() async throws {
        let apercu = #"{"destinataires_comptes":3,"destinataires_sans_compte":1,"participants_concernes":2}"#
        let s = FauxServeur([
            "GET /voyages/s1/exigences": (200, """
            {"campagne":{"avec_image":true,"avec_soins":false,"statut":"ouverte","ouverte_le":"2027-01-01T08:00:00Z","reference_externe":null},
             "codes":["autorisation_participation"],"manquants":1,"bloques":0,"prets":1,
             "lignes":[{"participant_id":"p1","nom":"Durand","prenom":"Léa","classe":"2A","etat":"pret","manque":false,
                        "cellules":[{"code":"autorisation_participation","etat":"remplie","bloquante":true}]},
                       {"participant_id":"p2","nom":"Martin","prenom":"Tom","classe":null,"etat":"bloque","manque":true,
                        "cellules":[{"code":"droit_image","etat":"refusee","bloquante":false}]}]}
            """),
            "GET /voyages/s1/relance/apercu": (200, apercu),
            "POST /voyages/s1/relance": (200, apercu),
        ])
        let c = client(s)
        let suivi = try await c.suiviSignaturesVoyage("s1")
        XCTAssertEqual(suivi.lignes.filter { VoyagesGestes.garder($0, "refus") }.map(\.participantId), ["p2"])
        XCTAssertEqual(suivi.lignes.filter { VoyagesGestes.garder($0, "prets") }.map(\.participantId), ["p1"])
        XCTAssertEqual(VoyagesGestes.detailSuivi(suivi.lignes[1]), "Image refusée · bloqué")
        XCTAssertEqual(VoyagesGestes.bilanSuivi(suivi.lignes), "2 élève(s), 1 dossier(s) incomplet(s), 1 refus.")
        let a = try await c.apercuRelanceVoyage("s1")
        XCTAssertEqual(a.destinatairesSansCompte, 1)
        _ = try await c.relancerSignaturesVoyage("s1")
        XCTAssertEqual(try objet(try XCTUnwrap(s.recues.last))["confirme"] as? Bool, true)
    }
}
