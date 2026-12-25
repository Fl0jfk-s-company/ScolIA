package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Voyages
import fr.scolia.mobile.core.detailVoyage
import fr.scolia.mobile.core.journalVoyagesFamille
import fr.scolia.mobile.core.partVoyage
import fr.scolia.mobile.core.voyagesAVenir
import fr.scolia.mobile.core.sortiesFamille
import java.time.LocalDate
import java.time.ZoneId

// Voyages et sorties (socle 42). Lecture seule : l'autorisation parentale, l'argent, la validation et les pièces restent
// sur le web (acte juridique et financier). Famille : « mon enfant » seulement. Encadrant : les sorties que je porte ou
// que j'encadre, avec le point de rendez-vous et les consignes. Seule la fiche d'appel d'étape se garde hors ligne (AppelsVoyage) ; un 403 ou un 404 se lit
// « aucune information ». Les photos du journal ne sont pas rapatriées.

private fun <T> directVoyages(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

val ecranVoyages = EcranDeclare(Voyages.MODULE) { m, _, _ -> EcranVoyages(m) }

val ecranMaPartVoyage = EcranDeclare(Voyages.MODULE_MA_PART) { m, _, _ -> EcranMaPartVoyage(m) }

@Composable
fun EcranVoyages(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        VoyagesEncadrant(modele)
    }
}

@Composable
fun EcranMaPartVoyage(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        VoyagesFamille(modele)
    }
}

// ---------- Famille et élève ----------

@Composable
private fun VoyagesFamille(modele: AppModele) {
    val client = modele.client!!
    Chargeur("voyages-famille", modele::sessionPerdue, {
        directVoyages(try { client.sortiesFamille() } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() })
    }) { voyages, _ ->
        Titre("Ma part et le journal des voyages")
        if (voyages.isEmpty()) Text("Aucun voyage à afficher.")
        voyages.forEach { v ->
            Ligne("${v.titre} · ${v.enfantPrenom}", "${Voyages.periode(v.debut, v.fin)} · ${Voyages.lieu(v.destination, v.destinationLibelle)}", fr.scolia.mobile.core.Sorties.libelleParticipant(v.etatParticipant))
            Text(Voyages.libelleEtat(v.etat), style = MaterialTheme.typography.bodySmall)
            v.pointRendezVous?.takeIf { it.isNotBlank() }?.let { Text("Rendez-vous : $it") }
            PartDuVoyage(modele, v.sortieId)
            HorizontalDivider()
        }
        if (voyages.isNotEmpty()) {
            Text("L'autorisation, les paiements et les pièces se font sur le web.", style = MaterialTheme.typography.bodySmall)
            JournalDesVoyages(modele)
        }
    }
}

@Composable
private fun PartDuVoyage(modele: AppModele, sortieId: String) {
    val client = modele.client!!
    Chargeur("part-$sortieId", modele::sessionPerdue, {
        directVoyages(try { client.partVoyage(sortieId) } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() })
    }) { parts, _ ->
        val aujourdhui = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
        parts.forEach { p ->
            Ligne("Ma part · ${p.elevePrenom}", "Versé ${Voyages.euros(p.verseCentimes)} sur ${Voyages.euros(p.partCentimes)}", Voyages.libelleReste(p))
            Voyages.prochaineEcheance(p, aujourdhui)?.let { Text("Prochaine échéance : ${it.date.takeLast(2)}/${it.date.substring(5, 7)}/${it.date.take(4)} · ${Voyages.euros(it.centimes)}", style = MaterialTheme.typography.bodySmall) }
        }
    }
}

@Composable
private fun JournalDesVoyages(modele: AppModele) {
    val client = modele.client!!
    Chargeur("journal-voyages", modele::sessionPerdue, {
        directVoyages(try { client.journalVoyagesFamille() } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() })
    }) { journaux, _ ->
        journaux.filter { it.publications.isNotEmpty() }.forEach { j ->
            Titre("Journal · ${j.titre}")
            Text(j.auteur, style = MaterialTheme.typography.bodySmall)
            j.publications.forEach { p ->
                Ligne(p.texte, Voyages.libellePhotos(p), Voyages.jourHeure(p.publieeLe))
            }
        }
    }
}

// ---------- Encadrant ----------

@Composable
private fun VoyagesEncadrant(modele: AppModele) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf<String?>(null) }
    AppelsEtapeVoyage(modele)
    Chargeur("voyages-encadrant", modele::sessionPerdue, {
        directVoyages(try { client.voyagesAVenir() } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() })
    }) { liste, _ ->
        Titre("Mes voyages et sorties à venir")
        if (liste.isEmpty()) Text("Aucun voyage à afficher.")
        Voyages.mesVoyagesDabord(liste).forEach { v ->
            Ligne(
                v.titre + if (v.estPorteur) " · je porte" else "",
                "${Voyages.periode(v.debut, v.fin)} · ${Voyages.lieu(v.destination, v.destinationLibelle)}",
                Voyages.libelleEtat(v.etat),
            )
            if (v.accesDetail) {
                OutlinedButton(
                    onClick = { ouvert = if (ouvert == v.id) null else v.id },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("voyage-${v.id}"),
                ) { Text(if (ouvert == v.id) "Masquer" else "Détail") }
                if (ouvert == v.id) DetailEncadrant(modele, v.id)
            }
            HorizontalDivider()
        }
        Text("La validation, l'argent, la liste des participants et les pièces se gèrent sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun DetailEncadrant(modele: AppModele, id: String) {
    val client = modele.client!!
    Chargeur("voyage-$id", modele::sessionPerdue, {
        directVoyages(try { client.detailVoyage(id) } catch (e: ErreurApi.Interdit) { null } catch (e: ErreurApi.Introuvable) { null })
    }) { d, _ ->
        if (d == null) {
            Text("Information non disponible.")
        } else {
            d.sortie.objectifs?.takeIf { it.isNotBlank() }?.let { Text("Objectifs : $it") }
            Ligne("Départ", Voyages.jourHeure(d.sortie.debut))
            Ligne("Retour", Voyages.jourHeure(d.sortie.fin))
            d.sortie.pointRendezVous?.takeIf { it.isNotBlank() }?.let { Ligne("Rendez-vous", it) }
            d.sortie.consignesTransport?.takeIf { it.isNotBlank() }?.let { Ligne("Consignes de transport", it) }
            Ligne("Porteur", d.porteurNom, "${d.nbInscrits} inscrit${if (d.nbInscrits > 1) "s" else ""}")
            d.encadrants.forEach { e ->
                Ligne("${e.prenom.orEmpty()} ${e.nom}".trim(), Voyages.libelleRoleEncadrant(e.role))
            }
        }
    }
}
