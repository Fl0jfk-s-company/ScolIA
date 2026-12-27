package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.ZoneOffset
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Aujourd'hui » et « Mon accueil » (socle 29, P8 à P16) : hors ligne borné, règles d'écran, widget neutre, contrat. */
class PortailTest {
    private fun client(s: Transport) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val page = """{"profil":"famille","jour":"2026-12-26","tuiles":[
      {"code":"afaire.famille","titre":"À faire","largeur":8,"etat":"ok","principal":"1 chose à faire","nombre":1,"lignes":[],"sur_geste":false},
      {"code":"vide","titre":"Vide","largeur":4,"etat":"vide","lignes":[],"sur_geste":false},
      {"code":"edt.enfants","titre":"Cours","largeur":4,"etat":"indisponible","lignes":[],"sur_geste":false}]}"""

    @Test
    fun l_accueil_se_relit_sans_reseau_24_h_puis_disparait_et_ne_survit_pas_a_la_revocation() = runTest {
        var statut = 200
        val t = object : Transport {
            override suspend fun executer(requete: RequeteHttp) = ReponseHttp(statut, if (statut == 200) page else "")
        }
        var maintenant = 1_000_000L
        val cache = CacheMemoire()
        val l = LecteurHorsLigne(client(t), cache, { "u|e" }, { maintenant }, { ZoneOffset.UTC })
        assertFalse(l.lire(Portail.chemin(null), PageAujourdhui.serializer()).horsLigne)
        statut = 503
        maintenant += 23L * 3_600_000
        val hors = l.lire(Portail.chemin(null), PageAujourdhui.serializer())
        assertTrue(hors.horsLigne)
        assertEquals(1_000_000L, hors.horodatageMs)
        maintenant += 2L * 3_600_000
        assertFailsWith<ErreurApi> { l.lire(Portail.chemin(null), PageAujourdhui.serializer()) }
        statut = 200
        l.lire(Portail.chemin(null), PageAujourdhui.serializer())
        assertEquals(1, cache.taille)
        statut = 401
        assertFailsWith<ErreurApi.NonAuthentifie> { l.lire(Portail.chemin(null), PageAujourdhui.serializer()) }
        assertEquals(0, cache.taille)
    }

    @Test
    fun une_tuile_sans_rien_a_dire_ne_s_affiche_pas_une_panne_se_dit() = runTest {
        val p = client(FauxServeur(mapOf("GET /portail/aujourdhui" to ReponseHttp(200, page)))).accueilAujourdhui()
        assertEquals(listOf("afaire.famille", "edt.enfants"), Portail.utiles(p).map { it.code })
        assertEquals("Indisponible pour le moment.", Portail.principal(p.tuiles[2]))
        assertEquals("/portail/aujourdhui?discret=true", Portail.chemin(true))
    }

    @Test
    fun le_widget_ne_dit_qu_un_nombre() {
        assertEquals("Ouvrez ScolIA pour mettre à jour", Portail.texteWidget(null))
        assertEquals("Rien à faire", Portail.texteWidget(0))
        assertEquals("1 chose à faire", Portail.texteWidget(1))
        assertEquals("4 choses à faire", Portail.texteWidget(4))
    }

    @Test
    fun rappels_et_traductions() {
        assertEquals("2027-01-05", Portail.date("05/01/2027").getOrThrow())
        assertNull(Portail.date(" ").getOrThrow())
        assertTrue(Portail.date("31/02/2027").isFailure && Portail.date("demain").isFailure)
        assertNull(Portail.rappelValide("  "))
        assertNull(Portail.rappelValide("x".repeat(Portail.RAPPEL_MAX + 1)))
        val r = RappelPersonnel("r1", "Livre", "2026-12-24", "e1", "Léa D.", fait = false, enRetard = true)
        assertEquals("En retard depuis le 24/12/2026 · Léa D.", Portail.detailRappel(r))
        assertEquals(EcrireRappel("Livre", "2026-12-24", "e1", true), Portail.basculer(r))
        val d = Dictionnaire("en", phrases = listOf(PhraseTraduite("Messages", "Messages (en)")))
        assertEquals("Messages (en)", Portail.traduire(d, "Messages"))
        assertEquals("Inconnu", Portail.traduire(d, "Inconnu"))
        assertEquals("Messages", Portail.traduire(null, "Messages"))
    }

    @Test
    fun tous_les_profils_ont_mon_accueil() {
        for (r in listOf("parent", "eleve", "prof", "compta")) assertTrue(Capacites.espacePour(me(r), emptyList()).contient(Portail.MODULE), r)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "portail",
            mapOf(
                "aujourdhui" to { c -> c.accueilAujourdhui() },
                "session" to { c -> assertFalse(c.sessionPortail().service!!.panne) },
                "langue" to { c -> c.dictionnairePortail() },
                "preferences" to { c -> c.preferencesPortail() },
                "preferences_enregistrer" to { c -> c.reglerPortail(ReglerPortail(modeDiscret = true)) },
                "mesurer" to { c -> c.mesurerPortail("accueil") },
                "rappels" to { c -> c.mesRappels() },
                "rappel_creer" to { c -> c.creerRappel(EcrireRappel("Livre")) },
                "rappel_modifier" to { c -> c.modifierRappel("r1", EcrireRappel("Livre", fait = true)) },
                "rappel_supprimer" to { c -> c.supprimerRappel("r1") },
                "retours" to { c -> c.mesRetours() },
                "retour_envoyer" to { c -> c.envoyerRetour(EnvoyerRetour("idee", "mobile", "Texte")) },
            ),
        )
    }
}
