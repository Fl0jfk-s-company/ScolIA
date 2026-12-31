#if os(iOS)
import ScolIACore
import SwiftUI

/// Lieu, horaires et téléphone de l'infirmerie (SAN-105), miroir de `CarteInfirmerie.kt`. Une information d'appoint : rien
/// si elle n'a pas pu être lue. Les lignes sont lues par l'écran (`.task`) : une vue vide ne lancerait pas la lecture.
func lignesInfirmerie(_ modele: AppModele) async -> [String] {
    (try? await modele.client?.declarationInfirmerie())?.lignes ?? []
}

struct CarteInfirmerie: View {
    let lignes: [String]

    var body: some View {
        VStack(alignment: .leading, spacing: 4) { ForEach(lignes, id: \.self) { Text($0) } }
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}
#endif
