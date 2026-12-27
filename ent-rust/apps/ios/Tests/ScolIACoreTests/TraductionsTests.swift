import XCTest
@testable import ScolIACore

final class TraductionsTests: XCTestCase {
    private func message(_ id: Int, _ etat: String, _ automatique: Bool = true) throws -> Message {
        let json = """
        {"id":"\(id)","fil_id":"f","corps":"x","created_at":"","pieces":[],
         "traduction":{"langue":"ar","etat":"\(etat)","automatique":\(automatique)}}
        """
        return try ApiClient.decodeur.decode(Message.self, from: Data(json.utf8))
    }

    func testSeulsLesCinqDerniersPartentDOffice() throws {
        let m = try (1...8).map { try message($0, "a_faire") } + [try message(9, "traduite")]
        let v = Traductions.aDemander(m, deja: [])
        XCTAssertEqual(v, ["8", "7", "6", "5", "4"])
        XCTAssertTrue(Traductions.aDemander(m, deja: Set(v)).isEmpty)
        let autres = [try message(1, "a_faire", false), try message(2, "echec")]
        XCTAssertTrue(Traductions.aDemander(autres, deja: []).isEmpty)
    }

    func testChaqueLangueASesPhrases() {
        for (l, _) in Traductions.langues.dropFirst() {
            XCTAssertNotEqual(Traductions.mention("fr"), Traductions.mention(l))
            XCTAssertNotEqual(Traductions.libelles("fr"), Traductions.libelles(l))
        }
        XCTAssertEqual(Traductions.avecLangue(["courrier_papier": .booleen(true)], "ar")["courrier_papier"], .booleen(true))
        XCTAssertEqual(Traductions.langueDe([:]), "fr")
    }
}
