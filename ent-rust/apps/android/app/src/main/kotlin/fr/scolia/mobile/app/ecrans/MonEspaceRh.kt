package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import fr.scolia.mobile.core.MaVisite
import fr.scolia.mobile.core.MonEcheance
import fr.scolia.mobile.core.PaieMoi
import fr.scolia.mobile.core.paieMesEcheances
import fr.scolia.mobile.core.paieMesVisites

/** Ce que l'écran sait de « Mon espace RH » : rien (chargement), pas de dossier, une erreur, ou les deux listes. */
private sealed interface EtatEspaceRh {
    data object Chargement : EtatEspaceRh
    data object SansDossier : EtatEspaceRh
    data class Erreur(val message: String) : EtatEspaceRh
    data class Pret(val echeances: List<MonEcheance>, val visites: List<MaVisite>) : EtatEspaceRh
}

/**
 * « Mon espace RH » dans « Mon compte » (socle 49, RH-S1) : mes échéances et mes visites, en lecture seule. Réservé au
 * personnel ; quelqu'un qui n'a pas de dossier RH (le serveur répond « introuvable ») ne voit **rien** de la section. Jamais
 * mis en cache hors ligne (échéances datées). L'avis d'une visite n'est jamais affiché : le serveur ne l'envoie pas.
 */
@Composable
fun SectionMonEspaceRh(modele: AppModele) {
    val client = modele.client ?: return
    var etat by remember { mutableStateOf<EtatEspaceRh>(EtatEspaceRh.Chargement) }
    LaunchedEffect(client) {
        etat = try {
            EtatEspaceRh.Pret(client.paieMesEcheances(), client.paieMesVisites())
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            EtatEspaceRh.Chargement
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
            EtatEspaceRh.Erreur(e.message ?: "Mise à jour requise.")
        } catch (e: ErreurApi.Introuvable) {
            EtatEspaceRh.SansDossier
        } catch (e: ErreurApi.Interdit) {
            EtatEspaceRh.SansDossier
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            EtatEspaceRh.Erreur(e.message ?: "Chargement impossible.")
        }
    }
    when (val e = etat) {
        EtatEspaceRh.Chargement, EtatEspaceRh.SansDossier -> Unit
        is EtatEspaceRh.Erreur -> Column(Modifier.testTag("mon-espace-rh")) {
            Titre("Mon espace RH")
            MessageErreur(e.message)
        }
        is EtatEspaceRh.Pret -> Column(Modifier.testTag("mon-espace-rh"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Titre("Mon espace RH")
            Text("Mes échéances", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
            if (e.echeances.isEmpty()) {
                Text(PaieMoi.AUCUNE_ECHEANCE, style = MaterialTheme.typography.bodySmall)
            }
            PaieMoi.trierEcheances(e.echeances).forEach { ech ->
                Ligne(
                    PaieMoi.libelleNature(ech.nature),
                    "${PaieMoi.date(ech.le)} · ${PaieMoi.phraseDelai(ech.joursRestants)}",
                    PaieMoi.libelleNiveau(ech.niveau),
                )
            }
            Text(
                "Mes visites",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.padding(top = 8.dp).semantics { heading() },
            )
            if (e.visites.isEmpty()) {
                Text(PaieMoi.AUCUNE_VISITE, style = MaterialTheme.typography.bodySmall)
            }
            e.visites.forEach { v ->
                Ligne(PaieMoi.libelleMotif(v.motif), PaieMoi.detailVisite(v).ifBlank { null }, PaieMoi.libelleEtat(v.etat))
            }
            Text(PaieMoi.AVIS_CONFIDENTIEL, style = MaterialTheme.typography.bodySmall)
        }
    }
}
