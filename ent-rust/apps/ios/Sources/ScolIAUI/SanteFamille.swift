#if os(iOS)
import ScolIACore
import SwiftUI

/// Une écriture à confirmer avant envoi.
private struct AConfirmer {
    let titre: String
    let texte: String
    let action: @MainActor () -> Void
}

/// « Famille et remise » d'un élève présent à l'infirmerie (socle 34, S2b), miroir de `SanteFamille.kt` : appeler d'un geste,
/// noter l'appel, demander un rappel, informer, remettre ou refuser. Lue à chaque ouverture (tracée), rien n'est conservé.
struct FicheFamilleSante: View {
    let modele: AppModele
    let mouvement: MouvementInfirmerie
    /// Rafraîchit la file après une remise.
    let remis: () -> Void

    @Environment(\.openURL) private var ouvrir
    @Environment(\.dismiss) private var fermer
    @State private var occupe = false
    @State private var info: String?
    @State private var erreur: String?
    @State private var accord = false
    @State private var mode: String?
    @State private var personne: String?
    @State private var piece = false
    @State private var confirmation: AConfirmer?

    var body: some View {
        List {
            if let info { Text(info).accessibilityIdentifier("famille-info") }
            if let erreur { MessageErreur(texte: erreur) }
            Chargeur(modele: modele, cle: "sante-famille-\(mouvement.id)", charger: {
                Lecture(valeur: try await modele.client!.familleSante(mouvement.id), horsLigne: false, horodatage: Date())
            }) { f, recharger in
                entete(f, recharger)
                joignables(f, recharger)
                avis(f, recharger)
                remise(f, recharger)
            }
        }
        .buttonStyle(.borderless)
        .navigationTitle(mouvement.eleveNom)
        .masqueSiCapture()
        .alert(confirmation?.titre ?? "", isPresented: Binding(get: { confirmation != nil }, set: { if !$0 { confirmation = nil } }),
               presenting: confirmation) { c in
            Button("Confirmer") { c.action() }
            Button("Annuler", role: .cancel) {}
        } message: { c in
            Text(c.texte)
        }
    }

    @ViewBuilder
    private func entete(_ f: FamilleSante, _ recharger: @escaping () -> Void) -> some View {
        if let c = f.consigne { Text(c).font(.headline).foregroundStyle(.red) }
        if !f.interdites.isEmpty {
            Section("Ne pas remettre à") {
                ForEach(f.interdites) { i in
                    Text(i.nom).foregroundStyle(.red)
                    if f.remise == nil {
                        Button("Se présente : refuser") {
                            refuser(i.nom, PresentationBody(personneId: i.personneId, cause: "interdite"), recharger)
                        }
                        .disabled(occupe)
                        .frame(minHeight: 44)
                    }
                }
            }
        }
        if f.majeur {
            Toggle("Élève majeur : il accepte que sa famille soit contactée ou vienne le chercher.", isOn: $accord)
                .accessibilityIdentifier("accord-majeur")
        }
    }

    @ViewBuilder
    private func joignables(_ f: FamilleSante, _ recharger: @escaping () -> Void) -> some View {
        Section("Joignables") {
            if f.joignables.isEmpty { Text("Aucune personne à contacter.") }
            ForEach(f.joignables) { j in
                Ligne(titre: j.nom,
                      detail: [j.relation, j.titulaire ? "responsable légal" : ""].filter { !$0.isEmpty }.joined(separator: " · "),
                      droite: j.peutRecuperer ? "peut récupérer" : "ne peut pas récupérer")
                if FamilleRemise.contactPermis(f, accord) {
                    ForEach(FamilleRemise.numeros(j), id: \.self) { n in
                        Button {
                            // Sans téléphonie (tablette), le numéro reste lisible.
                            if let u = URL(string: QuiAppeler.lienTel(n)) { ouvrir(u) }
                        } label: {
                            Label("Appeler \(n)", systemImage: "phone")
                        }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("appeler-\(j.personneId)")
                    }
                    if f.remise == nil {
                        Menu("Noter l'appel") {
                            ForEach(FamilleRemise.resultats, id: \.self) { r in
                                Button(FamilleRemise.libelleResultat(r)) { noter(f, j, r, recharger) }
                            }
                        }
                        .disabled(occupe)
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("noter-\(j.personneId)")
                    }
                }
                if f.remise == nil {
                    Button(j.peutRecuperer ? "Se présente sans pièce d'identité" : "Se présente : refuser") {
                        refuser(j.nom, FamilleRemise.presentation(j), recharger)
                    }
                    .disabled(occupe)
                    .frame(minHeight: 44)
                }
            }
            if f.remise == nil {
                Button("Une personne inconnue se présente") {
                    refuser("Personne inconnue", PresentationBody(cause: "inconnue"), recharger)
                }
                .disabled(occupe)
                .frame(minHeight: 44)
            }
        }
        if !f.appels.isEmpty {
            Section("Appels") {
                ForEach(Array(f.appels.enumerated()), id: \.offset) { _, a in
                    Ligne(titre: f.joignables.first { $0.personneId == a.personneId }?.nom ?? "Famille",
                          detail: FamilleRemise.libelleResultat(a.resultat),
                          droite: String(a.appeleLe.dropFirst(11).prefix(5)))
                }
            }
        }
    }

    @ViewBuilder
    private func avis(_ f: FamilleSante, _ recharger: @escaping () -> Void) -> some View {
        if FamilleRemise.avisPermis(f) {
            Section {
                Button(f.rappelDemande ? "Rappel déjà demandé" : "Demander de rappeler") {
                    confirmation = AConfirmer(titre: "Demander un rappel ?", texte: "Les responsables reçoivent « merci de rappeler l'infirmerie ».") {
                        agir(recharger) {
                            _ = try await modele.cles.executer(FamilleRemise.intentionRappel(f.mouvementId)) { k in
                                try await modele.client!.demanderRappelFamille(f.mouvementId, AccordMajeurBody(), cle: k)
                            }
                        }
                    }
                }
                .disabled(occupe || f.rappelDemande || f.remise != nil)
                .frame(minHeight: 44)
                .accessibilityIdentifier("famille-rappel")
                Button("Informer du passage") {
                    confirmation = AConfirmer(titre: "Informer la famille ?", texte: "Un avis neutre du passage est envoyé, sans motif.") {
                        agir(recharger) {
                            let r = try await modele.cles.executer(FamilleRemise.intentionInformation(f.mouvementId)) { k in
                                try await modele.client!.informerFamille(f.mouvementId, AccordMajeurBody(), cle: k)
                            }
                            info = r.nouvelle ? "Famille informée." : "La famille avait déjà été informée."
                        }
                    }
                }
                .disabled(occupe)
                .frame(minHeight: 44)
                .accessibilityIdentifier("famille-informer")
            }
        }
    }

    @ViewBuilder
    private func remise(_ f: FamilleSante, _ recharger: @escaping () -> Void) -> some View {
        Section("Remise") {
            if let faite = f.remise {
                Text("\(FamilleRemise.libelleMode(faite.mode)) à \(String(faite.remisLe.dropFirst(11).prefix(5))) (UTC).")
            } else {
                let modes = FamilleRemise.modes(f)
                if modes.isEmpty { Text("Aucune remise possible : appelez la direction.") }
                ForEach(modes, id: \.self) { m in
                    Button {
                        mode = m
                    } label: {
                        HStack {
                            Text(FamilleRemise.libelleMode(m))
                            Spacer()
                            if mode == m { Image(systemName: "checkmark") }
                        }
                    }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("mode-\(m)")
                }
                if let m = mode, FamilleRemise.accompagne(m) {
                    ForEach(FamilleRemise.remisables(f)) { j in
                        Button {
                            personne = j.personneId
                            piece = false
                        } label: {
                            HStack {
                                Text(j.nom)
                                Spacer()
                                if personne == j.personneId { Image(systemName: "checkmark") }
                            }
                        }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("remis-\(j.personneId)")
                    }
                    Toggle("Pièce d'identité contrôlée", isOn: $piece)
                        .accessibilityIdentifier("piece-controlee")
                }
                let manque = mode.flatMap { FamilleRemise.erreurRemise(f, $0, personne, piece, accord) }
                if let manque { Text(manque).font(.footnote) }
                Button("Remettre l'élève") { demanderRemise(f) }
                    .disabled(occupe || mode == nil || manque != nil)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("remettre")
            }
        }
    }

    private func demanderRemise(_ f: FamilleSante) {
        guard let m = mode else { return }
        let corps = FamilleRemise.corpsRemise(m, personne, piece, f.majeur && accord)
        let qui = f.joignables.first { $0.personneId == corps.personneId }?.nom
        let texte = [FamilleRemise.libelleMode(m), qui].compactMap { $0 }.joined(separator: " : ")
        confirmation = AConfirmer(titre: "Confirmer la remise ?", texte: texte) {
            agir({ remis(); fermer() }) {
                _ = try await modele.cles.executer(FamilleRemise.intentionRemise(f.mouvementId, corps)) { k in
                    try await modele.client!.remettreEleveSante(f.mouvementId, corps, cle: k)
                }
            }
        }
    }

    private func noter(_ f: FamilleSante, _ j: JoignableSante, _ resultat: String, _ recharger: @escaping () -> Void) {
        let corps = AppelFamilleBody(personneId: j.personneId, resultat: resultat, accordMajeur: f.majeur && accord)
        agir(recharger) {
            _ = try await modele.cles.executer(FamilleRemise.intentionAppel(f.mouvementId, corps)) { k in
                try await modele.client!.noterAppelFamille(f.mouvementId, corps, cle: k)
            }
        }
    }

    private func refuser(_ qui: String, _ corps: PresentationBody, _ recharger: @escaping () -> Void) {
        confirmation = AConfirmer(titre: "Refuser la remise ?", texte: "\(qui) : la présentation est tracée et la direction doit être appelée.") {
            agir(recharger) {
                let r = try await modele.cles.executer(FamilleRemise.intentionRefus(mouvement.id, corps)) { k in
                    try await modele.client!.refuserPresentation(mouvement.id, corps, cle: k)
                }
                info = r.consigne
            }
        }
    }

    private func agir(_ succes: @escaping @MainActor () -> Void, _ travail: @escaping @MainActor () async throws -> Void) {
        occupe = true
        info = nil
        erreur = nil
        Task { @MainActor in
            defer { occupe = false }
            do {
                try await travail()
                succes()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
                return
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
