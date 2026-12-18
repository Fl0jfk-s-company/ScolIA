package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.clickable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import fr.scolia.mobile.core.MonBulletin
import fr.scolia.mobile.core.MonBulletinResume
import fr.scolia.mobile.core.PaieBulletins
import fr.scolia.mobile.core.paieMesBulletins
import fr.scolia.mobile.core.paieMonBulletin

/** Ce que l'écran sait de « Mes bulletins » : chargement, pas de dossier, une erreur, ou la liste. */
private sealed interface EtatBulletins {
    data object Chargement : EtatBulletins
    data object SansDossier : EtatBulletins
    data class Erreur(val message: String) : EtatBulletins
    data class Liste(val bulletins: List<MonBulletinResume>) : EtatBulletins
}

/**
 * « Mes bulletins » dans « Mon compte » (socle 49, RH16) : la liste de mes bulletins validés, et le détail de l'un d'eux au
 * toucher (l'ouverture est journalisée par le serveur). Réservé au personnel ; quelqu'un sans dossier RH ne voit rien de la
 * section. Jamais mis en cache hors ligne (données de paie). Le serveur n'envoie rien d'interne.
 */
@Composable
fun SectionMesBulletins(modele: AppModele) {
    val client = modele.client ?: return
    var etat by remember { mutableStateOf<EtatBulletins>(EtatBulletins.Chargement) }
    var ouvert by remember { mutableStateOf<MonBulletin?>(null) }
    var erreurDetail by remember { mutableStateOf<String?>(null) }
    var demande by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(client) {
        etat = try {
            EtatBulletins.Liste(client.paieMesBulletins())
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            EtatBulletins.Chargement
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
            EtatBulletins.Erreur(e.message ?: "Mise à jour requise.")
        } catch (e: ErreurApi.Introuvable) {
            EtatBulletins.SansDossier
        } catch (e: ErreurApi.Interdit) {
            EtatBulletins.SansDossier
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            EtatBulletins.Erreur(e.message ?: "Chargement impossible.")
        }
    }
    LaunchedEffect(demande) {
        val id = demande ?: return@LaunchedEffect
        erreurDetail = null
        try {
            ouvert = client.paieMonBulletin(id)
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreurDetail = e.message ?: "Bulletin indisponible."
        }
    }
    when (val e = etat) {
        EtatBulletins.Chargement, EtatBulletins.SansDossier -> Unit
        is EtatBulletins.Erreur -> Column(Modifier.testTag("mes-bulletins")) {
            Titre("Mes bulletins")
            MessageErreur(e.message)
        }
        is EtatBulletins.Liste -> Column(Modifier.testTag("mes-bulletins"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Titre("Mes bulletins")
            val b = ouvert
            if (b != null) {
                DetailBulletin(b) { ouvert = null; demande = null }
            } else {
                MessageErreur(erreurDetail)
                if (e.bulletins.isEmpty()) {
                    Text(PaieBulletins.AUCUN_BULLETIN, style = MaterialTheme.typography.bodySmall)
                }
                e.bulletins.forEach { r ->
                    Ligne(
                        PaieBulletins.titreListe(r),
                        PaieBulletins.detailListe(r),
                        modifier = Modifier.clickable(onClickLabel = "Ouvrir le bulletin") { demande = r.id },
                    )
                }
                Text(PaieBulletins.CONFIDENTIEL, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun DetailBulletin(b: MonBulletin, fermer: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.testTag("bulletin-detail")) {
        Text(
            "Bulletin de ${PaieBulletins.periode(b.resume.annee, b.resume.mois)}",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        Text("N° ${b.resume.numero}", style = MaterialTheme.typography.bodySmall)
        PaieBulletins.groupes(b).forEach { (titre, lignes) ->
            Text(titre, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp).semantics { heading() })
            lignes.forEach { l ->
                Ligne(
                    PaieBulletins.libelleRubrique(l.rubrique),
                    l.tauxSalPm?.let { "Base ${PaieBulletins.euros(l.baseCentimes)} · ${PaieBulletins.taux(it)}" },
                    PaieBulletins.euros(l.montantSalCentimes),
                )
            }
        }
        HorizontalDivider()
        Ligne("Brut", null, PaieBulletins.euros(b.resume.brutCentimes))
        Ligne("Total des cotisations salariales", null, PaieBulletins.euros(b.totalCotisationsSalCentimes))
        Ligne("Net avant impôt sur le revenu", null, PaieBulletins.euros(b.netAvantPasCentimes))
        Ligne("Impôt à la source (${PaieBulletins.taux(b.pasTauxPm)})", null, PaieBulletins.euros(b.pasCentimes))
        Ligne("Net à payer", null, PaieBulletins.euros(b.resume.netAPayerCentimes))
        Ligne("Net imposable", null, PaieBulletins.euros(b.netImposableCentimes))
        OutlinedButton(onClick = fermer) { Text("Retour à la liste") }
    }
}
