package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.LigneEtatService
import fr.scolia.mobile.core.MonEngagement
import fr.scolia.mobile.core.MonEtatService
import fr.scolia.mobile.core.MonSolde
import fr.scolia.mobile.core.PaieMonService
import fr.scolia.mobile.core.paieContesterEtat
import fr.scolia.mobile.core.paieMesCompteurs
import fr.scolia.mobile.core.paieMesEngagements
import fr.scolia.mobile.core.paieMonEtatService
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.util.UUID

/** Ce que l'écran sait de « Mon service » : chargement, pas de dossier, une erreur, ou mes compteurs et mes engagements. */
private sealed interface EtatService {
    data object Chargement : EtatService
    data object SansDossier : EtatService
    data class Erreur(val message: String) : EtatService
    data class Pret(val compteurs: List<MonSolde>, val engagements: List<MonEngagement>) : EtatService
}

/**
 * « Mon service » dans « Mon compte » (socle 49, RH-M1) : mes compteurs (congés, heures), mes engagements et qui me paie, mon
 * état de service du mois avec la contestation d'une ligne tant que l'état n'est pas arrêté. Réservé au personnel ; quelqu'un
 * sans dossier RH ne voit rien de la section. Jamais mis en cache hors ligne. **Aucun montant** n'est affiché.
 */
@Composable
fun SectionMonServiceRh(modele: AppModele) {
    val client = modele.client ?: return
    var etat by remember { mutableStateOf<EtatService>(EtatService.Chargement) }
    LaunchedEffect(client) {
        etat = try {
            EtatService.Pret(client.paieMesCompteurs(), client.paieMesEngagements())
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            EtatService.Chargement
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
            EtatService.Erreur(e.message ?: "Mise à jour requise.")
        } catch (e: ErreurApi.Introuvable) {
            EtatService.SansDossier
        } catch (e: ErreurApi.Interdit) {
            EtatService.SansDossier
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            EtatService.Erreur(e.message ?: "Chargement impossible.")
        }
    }
    when (val e = etat) {
        EtatService.Chargement, EtatService.SansDossier -> Unit
        is EtatService.Erreur -> Column(Modifier.testTag("mon-service-rh")) {
            Titre("Mon service")
            MessageErreur(e.message)
        }
        is EtatService.Pret -> Column(Modifier.testTag("mon-service-rh"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Titre("Mon service")
            Text("Mes compteurs", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
            if (e.compteurs.isEmpty()) Text(PaieMonService.AUCUN_COMPTEUR, style = MaterialTheme.typography.bodySmall)
            e.compteurs.forEach { s -> Ligne(s.libelle, null, PaieMonService.phraseSolde(s)) }
            Text(
                "Mes engagements",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(top = 8.dp).semantics { heading() },
            )
            if (e.engagements.isEmpty()) Text(PaieMonService.AUCUN_ENGAGEMENT, style = MaterialTheme.typography.bodySmall)
            e.engagements.forEach { g ->
                Ligne(
                    PaieMonService.libelleNature(g.natureEngagement),
                    "${PaieMonService.phrasePeriode(g)} · ${PaieMonService.phraseEngagement(g)}",
                    if (g.confirme) "Confirmé" else "À confirmer",
                )
            }
            EtatDuMois(modele)
        }
    }
}

@Composable
private fun EtatDuMois(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var mois by remember { mutableStateOf(PaieMonService.premierDuMois(LocalDate.now())) }
    var rechargement by remember { mutableIntStateOf(0) }
    var etats by remember { mutableStateOf<List<MonEtatService>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var contestee by remember { mutableStateOf<Pair<MonEtatService, LigneEtatService>?>(null) }
    var objet by remember { mutableStateOf("") }
    var cle by remember { mutableStateOf(UUID.randomUUID().toString()) }
    var occupe by remember { mutableStateOf(false) }
    var confirmation by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(mois) {
        contestee = null
        objet = ""
    }
    LaunchedEffect(client, mois, rechargement) {
        etats = null
        try {
            etats = client.paieMonEtatService(mois)
            erreur = null
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: "Chargement impossible."
        }
    }
    Text(
        "Mon état de service · ${PaieMonService.moisEnLettres(mois)}",
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(top = 8.dp).semantics { heading() },
    )
    OutlinedButton(
        onClick = { mois = PaieMonService.moisPrecedent(mois) },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
    ) { Text("Mois précédent") }
    OutlinedButton(
        onClick = { mois = PaieMonService.moisSuivant(mois) },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
    ) { Text("Mois suivant") }
    MessageErreur(erreur)
    confirmation?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    val c = contestee
    if (c != null) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.testTag("contester-ligne-service")) {
            Text("Contester : ${PaieMonService.phraseLigne(c.second)}", style = MaterialTheme.typography.titleSmall)
            Text(PaieMonService.AIDE_CONTESTATION, style = MaterialTheme.typography.bodySmall)
            OutlinedTextField(
                objet,
                { objet = it.take(300) },
                label = { Text("Ce qui ne va pas") },
                minLines = 2,
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                onClick = {
                    occupe = true
                    portee.launch {
                        try {
                            client.paieContesterEtat(c.first.etatId, c.second.id, objet, cle)
                            contestee = null
                            objet = ""
                            cle = UUID.randomUUID().toString()
                            confirmation = PaieMonService.CONTESTATION_ENVOYEE
                            erreur = null
                            rechargement++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "Envoi impossible."
                        } finally {
                            occupe = false
                        }
                    }
                },
                enabled = PaieMonService.objetValide(objet) && !occupe,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Envoyer la contestation") }
            OutlinedButton(
                onClick = { contestee = null; objet = "" },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Renoncer") }
        }
    }
    val l = etats
    if (l != null && l.isEmpty()) Text(PaieMonService.AUCUN_ETAT, style = MaterialTheme.typography.bodySmall)
    l?.forEach { e ->
        Text(PaieMonService.libelleEtat(e.etat), style = MaterialTheme.typography.titleSmall)
        if (!PaieMonService.contestable(e)) Text(PaieMonService.ETAT_FIGE, style = MaterialTheme.typography.bodySmall)
        e.lignes.forEach { ligne ->
            Ligne(
                PaieMonService.phraseLigne(ligne),
                null,
                null,
                modifier = if (PaieMonService.contestable(e)) {
                    Modifier.clickable(onClickLabel = "Contester cette ligne") { contestee = e to ligne; cle = UUID.randomUUID().toString() }
                } else {
                    Modifier
                },
            )
        }
    }
}
