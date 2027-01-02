#if os(iOS)
import ScolIACore
import SwiftUI

// Fiche élève allégée (socle 2, E10), miroir de `FicheEleve.kt` (écrans). Recherche puis fiche : désignation, classe,
// pastilles autorisées. Jamais l'état civil ni les identifiants (l'appli ne les décode pas), jamais le cache hors ligne ;
// le serveur juge (portée, élèves protégés = 404).

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

struct EcranEleves: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var decalage = 0

    var body: some View {
        List {
            Section {
                TextField("Nom ou prénom", text: $saisie)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("eleves-recherche")
                if !FicheEleve.termeRecevable(saisie) { Text("Au moins deux caractères.").font(Academie.police(.caption)).foregroundStyle(.red) }
                Button("Rechercher") {
                    if FicheEleve.termeRecevable(saisie) { terme = saisie.trimmingCharacters(in: .whitespaces); decalage = 0 }
                }
                .accessibilityIdentifier("eleves-chercher")
            }
            Chargeur(modele: modele, cle: "eleves|\(terme)|\(decalage)", charger: {
                direct(try await sansAcces(EleveListe()) { try await modele.client!.listerEleves(terme, decalage: decalage) })
            }) { l, _ in
                Text(FicheEleve.resume(l)).font(Academie.police(.subheadline))
                ForEach(l.eleves) { e in
                    NavigationLink {
                        FicheAllegee(modele: modele, ligne: e)
                    } label: {
                        Ligne(titre: FicheEleve.nomComplet(e),
                              detail: [e.classe, e.statut == "actif" ? nil : FicheEleve.libelleStatut(e.statut)].compactMap { $0 }.joined(separator: " — "))
                    }
                }
                HStack {
                    if l.decalage > 0 { Button("Précédents") { decalage = max(0, decalage - FicheEleve.page) } }
                    if FicheEleve.encore(l) { Button("Suivants") { decalage += FicheEleve.page }.accessibilityIdentifier("eleves-suivants") }
                }
                .buttonStyle(.bordered)
            }
        }
        .navigationTitle("Élèves")
    }
}

/// 403 : une liste vide, sans dire pourquoi.
private func sansAcces<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide }
}

private struct FicheAllegee: View {
    let modele: AppModele
    let ligne: EleveLigne

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "fiche-\(ligne.id)", charger: {
                // 403 et 404 (hors portée, élève protégé) : même message, sans dire si l'élève existe.
                do { return direct(Optional(try await modele.client!.ficheEleve(ligne.id))) }
                catch ErreurApi.interdit { return direct(Optional<EleveAllege>.none) }
                catch ErreurApi.introuvable { return direct(Optional<EleveAllege>.none) }
            }) { f, _ in
                if let f {
                    Ligne(titre: "Classe", detail: f.classe ?? "Non renseignée")
                    Ligne(titre: "Situation", detail: FicheEleve.libelleStatut(f.status))
                    if let r = f.regime { Ligne(titre: "Régime", detail: r) }
                    if let s = f.site { Ligne(titre: "Site", detail: s) }
                } else {
                    Text("Information non disponible.")
                }
            }
            Section("Points d'attention") {
                Chargeur(modele: modele, cle: "synthese-\(ligne.id)", charger: {
                    do { return direct(try await modele.client!.syntheseEleve(ligne.id).pastilles) }
                    catch ErreurApi.interdit { return direct([Pastille]()) }
                    catch ErreurApi.introuvable { return direct([Pastille]()) }
                }) { pastilles, _ in
                    if pastilles.isEmpty { Text("Rien à signaler.") }
                    ForEach(FicheEleve.ordonnees(pastilles), id: \.code) { p in
                        Ligne(titre: p.libelle,
                              detail: [FicheEleve.echeance(p, dateFr: dateFr), p.valeurCode].compactMap { $0 }.joined(separator: " — "),
                              droite: FicheEleve.libelleGravite(p.gravite))
                    }
                }
            }
            FaitsAccueilDeLEleve(modele: modele, eleveId: ligne.id)
            AppelerFamille(modele: modele, eleveId: ligne.id)
        }
        .navigationTitle(FicheEleve.nomComplet(ligne))
        .masqueSiCapture()
    }
}
#endif
