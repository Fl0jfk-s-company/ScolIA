#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAide = EcranDeclare(.aide) { EcranAide(modele: $0.modele) }

/// Poser une question, voir l'état du service, suivre son parcours, lire les nouveautés.
struct EcranAide: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var question = ""
    @State private var erreur: String?
    @State private var envoi = false
    @State private var voirPasses = false

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Section {
                TextField("Comment faire pour… ?", text: $saisie).submitLabel(.search).onSubmit(chercher)
                Button("Chercher", action: chercher).disabled(saisie.trimmingCharacters(in: .whitespaces).isEmpty)
                if !question.isEmpty {
                    Chargeur(modele: modele, cle: "aide-q:\(question)", charger: {
                        Lecture(valeur: try await modele.client!.chercherAide(question), horsLigne: false, horodatage: Date())
                    }) { l, _ in
                        if l.isEmpty { Text(Aide.rienTrouve) }
                        ForEach(l) { FicheAideVue(modele: modele, fiche: $0) }
                    }
                }
            }
            Section("État du service") {
                Chargeur(modele: modele, cle: "etat-service", charger: {
                    Lecture(valeur: try await modele.client!.etatService(), horsLigne: false, horodatage: Date())
                }) { e, recharger in etat(e, recharger) }
            }
            Chargeur(modele: modele, cle: "aide", charger: {
                Lecture(valeur: try await modele.client!.aide(), horsLigne: false, horodatage: Date())
            }) { a, recharger in fiches(a, recharger) }
        }
    }

    private func chercher() { question = saisie.trimmingCharacters(in: .whitespacesAndNewlines) }

    @ViewBuilder private func fiches(_ a: VueAide, _ recharger: @escaping () -> Void) -> some View {
        ForEach((a.nouveautes ?? []).filter { !($0.vue ?? false) }) { n in
            Section("Quoi de neuf") {
                ForEach(n.notes ?? [], id: \.self) { Text($0) }
                Button("J'ai lu") { agir { try await modele.client!.marquerAide(Aide.codeNouveaute(n.version)); recharger() } }.disabled(envoi)
            }
        }
        if let p = a.parcours, !p.isEmpty {
            Section {
                ForEach(p) { FicheAideVue(modele: modele, fiche: $0) }
            } header: { Text("Prise en main") } footer: { Text(Aide.avancement(p)) }
        }
        Section("Toutes les fiches") { ForEach(a.fiches ?? []) { FicheAideVue(modele: modele, fiche: $0) } }
    }

    @ViewBuilder private func etat(_ e: EtatService, _ recharger: @escaping () -> Void) -> some View {
        if let a = Aide.avis(e.avis) {
            Text(a).font(.headline).foregroundStyle(.red)
            ForEach(e.avis?.eleves ?? []) { Ligne(titre: $0.eleve ?? "", detail: $0.classe) }
        }
        let enCours = e.enCours ?? []
        if enCours.isEmpty { Text(Aide.toutVaBien) }
        ForEach(enCours) { incident($0) }
        ForEach(e.maintenances ?? []) { m in
            Ligne(titre: "Maintenance prévue", detail: "\(Aide.creneau(m)) · \(m.description ?? "")")
        }
        let passes = e.passes ?? []
        if !passes.isEmpty {
            Button(voirPasses ? "Masquer les incidents passés" : "Voir les incidents passés") { voirPasses.toggle() }
            if voirPasses { ForEach(passes) { incident($0) } }
        }
        if e.peutAlerter ?? false {
            Toggle("M'écrire à chaque incident", isOn: Binding(get: { e.alerte ?? false }, set: { v in
                agir { try await modele.client!.reglerAlerteService(v); recharger() }
            })).disabled(envoi)
        }
    }

    private func incident(_ i: IncidentService) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(i.titre ?? "").font(.headline)
            Text(Aide.detail(i)).font(.caption)
            ForEach(Array((i.points ?? []).enumerated()), id: \.offset) { _, p in
                Text("\(ParlerQuelquun.dateHeure(p.le ?? "")) : \(p.texte ?? "")")
            }
            if let c = i.compteRendu { Text(c) }
        }
    }

    private func agir(_ bloc: @escaping @MainActor () async throws -> Void) {
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            erreur = nil
            do {
                try await bloc()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                if !(error is CancellationError) { erreur = error.localizedDescription }
            }
        }
    }
}

/// Une fiche repliée ; l'ouvrir la marque lue (au mieux : une panne ici ne se voit pas).
struct FicheAideVue: View {
    let modele: AppModele
    let fiche: FicheAide
    var ouverteDAbord = false
    @State private var ouverte: Bool?
    @State private var marquee = false

    var body: some View {
        DisclosureGroup(isExpanded: Binding(get: { ouverte ?? ouverteDAbord }, set: { basculer($0) })) {
            ForEach(Array((fiche.etapes ?? []).enumerated()), id: \.offset) { i, e in Text("\(i + 1). \(e)") }
            if let a = fiche.astuce { Text(a).font(.footnote).foregroundStyle(.secondary) }
        } label: {
            Text((fiche.titre ?? "") + ((fiche.lue ?? false) || marquee ? " (lue)" : ""))
        }
    }

    private func basculer(_ v: Bool) {
        ouverte = v
        guard v, !(fiche.lue ?? false), !marquee else { return }
        marquee = true
        let (client, code) = (modele.client, fiche.code)
        Task { @MainActor in try? await client?.marquerAide(code) }
    }
}

/// Le « ? » en haut de chaque écran : ses fiches, sans quitter ce que l'on fait.
struct AideDeLEcran: View {
    let modele: AppModele
    let module: Module
    let toutVoir: () -> Void
    @Environment(\.dismiss) private var fermer

    var body: some View {
        NavigationStack {
            List {
                if let ecran = Aide.ecranWeb(module.id) {
                    Chargeur(modele: modele, cle: "aide-ecran:\(ecran)", charger: {
                        Lecture(valeur: try await modele.client!.chercherAide("", ecran: ecran), horsLigne: false, horodatage: Date())
                    }) { l, _ in
                        if l.isEmpty { Text(Aide.rienIci) }
                        ForEach(l) { f in FicheAideVue(modele: modele, fiche: f, ouverteDAbord: f.id == l.first?.id) }
                    }
                } else {
                    Text(Aide.rienIci)
                }
                Button("Toute l'aide") { fermer(); toutVoir() }
            }
            .navigationTitle("Aide : \(module.titre)")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { fermer() } } }
        }
    }
}
#endif
