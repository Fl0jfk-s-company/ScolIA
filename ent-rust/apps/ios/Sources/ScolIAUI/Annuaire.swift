#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAnnuaire = EcranDeclare(.annuaire) { EcranAnnuaire(modele: $0.modele, espace: $0.espace) }
let ecranMonService = EcranDeclare(.monService) { EcranMonService(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Annuaire interne (personnels, socle 6, lot P12), miroir d'`Annuaire.kt` : retrouver un collègue par son nom ou sa
/// fonction. Jamais de téléphone ; chaque lecture passe par le serveur (droit `personnels.annuaire`), rien n'est gardé
/// hors ligne.
struct EcranAnnuaire: View {
    let modele: AppModele
    let espace: Espace
    @State private var saisie = ""

    var body: some View {
        let recherche = Annuaire.recherche(saisie)
        List {
            Section {
                TextField("Un nom ou une fonction", text: $saisie)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("annuaire-recherche")
            }
            Chargeur(modele: modele, cle: "annuaire-\(recherche)", charger: { direct(try await modele.client!.annuaire(recherche: recherche)) }) { liste, _ in
                Section {
                    if liste.isEmpty { Text("Aucun collègue ne correspond.") }
                    ForEach(liste) { a in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(Annuaire.ligne(a))
                            if let e = a.email { Text(e).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        }
                        .frame(minHeight: 44, alignment: .leading)
                        .accessibilityElement(children: .combine)
                        if Annuaire.presenceDemandable(a, espace: espace) { PresenceCollegue(modele: modele, agent: a) }
                    }
                    if liste.count >= Annuaire.limite {
                        Text("Seuls les \(Annuaire.limite) premiers sont affichés : précisez la recherche.").font(Academie.police(.footnote))
                    }
                }
            }
        }
        .navigationTitle("Annuaire")
    }
}

/// « Est-il là ? » : demandé d'un geste, jamais affiché d'office ; la réponse vient de l'emploi du temps, sans dire où.
private struct PresenceCollegue: View {
    let modele: AppModele
    let agent: AgentResume
    @State private var phrase: String?
    @State private var enCours = false

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let p = phrase { Text(p).font(.subheadline) }
            Button(phrase == nil ? "Est-ce que cette personne est là ?" : "Vérifier de nouveau") { demander() }
                .frame(minHeight: 44)
                .disabled(enCours)
                .buttonStyle(.borderless)
                .accessibilityLabel("Est-ce que \(agent.nomAffiche) est là en ce moment ?")
        }
    }

    private func demander() {
        guard let client = modele.client, let id = agent.userId, !enCours else { return }
        enCours = true
        Task { @MainActor in
            defer { enCours = false }
            do {
                phrase = Annuaire.phrasePresence(try await client.presenceMaintenant(id))
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch {
                phrase = error.localizedDescription
            }
        }
    }
}

/// Mon service (personnels, socle 6, lot P12) : mes services de l'année et mes heures attribuées et dues.
struct EcranMonService: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mon-service", charger: { direct(try await modele.client!.mesServices()) }) { m, _ in
                Section {
                    Text(Annuaire.bilanHeures(m)).font(Academie.police(.headline)).accessibilityIdentifier("service-bilan")
                }
                Section("Services") {
                    if m.services.isEmpty { Text("Aucun service enregistré pour vous cette année.") }
                    ForEach(m.services) { s in Text(Annuaire.ligneService(s)).frame(minHeight: 44, alignment: .leading) }
                }
                let codes = Array(Set(m.alertes.map { $0.code })).sorted()
                if !codes.isEmpty {
                    Section("À vérifier") {
                        ForEach(codes, id: \.self) { Text(Annuaire.libelleAlerte($0)) }
                    }
                }
            }
        }
        .navigationTitle("Mon service")
    }
}
#endif
