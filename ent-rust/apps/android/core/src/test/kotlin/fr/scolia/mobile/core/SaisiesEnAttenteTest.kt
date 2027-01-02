package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals

/** Saisies hors ligne : session expirée puis reconnexion, sans jamais passer sous le compte d'une autre personne. */
class SaisiesEnAttenteTest {
    private val moi = "https://a.test|u1"
    private val autre = "https://a.test|u2"
    private val t = 1_000_000L

    private fun saisies(magasin: Cache) = SaisiesEnAttente(magasin, { t }, { t + 3_600_000 })

    /** Saisit, laisse la session expirer, connecte une autre personne, puis revient (appli relancée). */
    private fun expirationPuisRetour(noter: SaisiesEnAttente.() -> Unit, compter: SaisiesEnAttente.() -> Int) {
        val magasin = CacheMemoire()
        val s = saisies(magasin)
        s.ouvrir(moi)
        s.noter()
        val attendu = s.compter()
        assertEquals(true, attendu > 0)
        s.fermer()
        assertEquals(0, s.compter())
        s.ouvrir(autre)
        assertEquals(0, s.compter(), "rien de la personne précédente")
        s.fermer()
        s.ouvrir(moi)
        assertEquals(attendu, s.compter())
        val relancee = saisies(magasin)
        relancee.ouvrir(moi)
        assertEquals(attendu, relancee.compter())
        relancee.abandonner()
        assertEquals(0, relancee.compter())
        val apres = saisies(magasin)
        apres.ouvrir(moi)
        assertEquals(0, apres.compter(), "la déconnexion voulue supprime")
    }

    @Test
    fun retirer_un_etablissement_garde_les_autres() {
        val magasin = CacheMemoire()
        val s = saisies(magasin)
        listOf("a|u1", "a|u2", "b|u3").forEach {
            s.ouvrir(it)
            s.appel.noter("a1", "e1", "absent", null)
            s.enregistrerAppel()
        }
        // Le comptoir du CDI partage le magasin : compté et retiré avec l'établissement, gardé chez l'autre.
        listOf("a|u1", "b|u3").forEach { p ->
            FileComptoir(magasin, { p }, { t }).ajouter(OperationComptoir("k-$p", "retour", "L1", null, t))
        }
        assertEquals(3, s.nbDe("a"))
        s.retirer("a")
        assertEquals(0, s.nbDe("a"))
        assertEquals(2, s.nbDe("b"))
        assertEquals("b|u3", s.proprietaire)
        assertEquals(1, s.appel.nbEnAttente())
    }

    @Test
    fun se_connecter_n_ecrit_rien_et_le_comptoir_seul_est_compte() {
        val magasin = CacheMemoire()
        val s = saisies(magasin)
        s.ouvrir("a|u1")
        s.enregistrerAppel()
        assertEquals(null, magasin.lire(ProprietairesSaisies.CLE), "aucune écriture tant que rien n'est saisi")
        FileComptoir(magasin, { "a|u1" }, { t }).ajouter(OperationComptoir("k", "retour", "L1", null, t))
        assertEquals(1, s.nbDe("a"))
        s.retirer("a")
        assertEquals(0, s.nbDe("a"))
    }

    @Test
    fun appel_de_classe() = expirationPuisRetour({
        appel.noter("a1", "e1", "absent", null)
        enregistrerAppel()
    }, { appel.nbEnAttente() })

    @Test
    fun retenues() = expirationPuisRetour({
        retenue.noter("s1", PointerRetenueBody(listOf(PointageRetenue("p1", "present"))))
        enregistrerRetenue()
    }, { retenue.nbEnAttente() })

    @Test
    fun appels_de_voyage() = expirationPuisRetour({
        voyage.noter("sortie", "etape", listOf("p1"))
        enregistrerVoyage()
    }, { voyage.nbEnAttente() })

    @Test
    fun appel_de_nuit_et_examen() {
        expirationPuisRetour({
            nuit.noter(PointageEnAttente("n1", "e1", "present", "2027-01-01T21:00:00Z"))
            enregistrerNuit()
        }, { nuit.enAttente().size })
        expirationPuisRetour({
            examen.noter(GesteExamen("se1", "c1", "present", le = "2027-01-01T08:00:00Z"))
            enregistrerExamen()
        }, { examen.enAttente().size })
    }

    @Test
    fun hors_session_rien_ne_se_garde_et_l_effacement_ordonne_vide_tout() {
        val magasin = CacheMemoire()
        val s = saisies(magasin)
        s.appel.noter("a1", "e1", "absent", null)
        s.enregistrerAppel()
        s.ouvrir(moi)
        assertEquals(0, s.nbEnAttente())
        s.appel.noter("a1", "e1", "absent", null)
        s.enregistrerAppel()
        s.toutEffacer()
        val apres = saisies(magasin)
        apres.ouvrir(moi)
        assertEquals(0, apres.nbEnAttente())
    }
}
