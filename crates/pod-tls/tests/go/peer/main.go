// A TLS 1.3 peer of Go's crypto/tls (Go 1.24 or later) with the group
// X25519MLKEM768 alone, for tests/tls_hybrid.rs: a stack that pod-tls did
// not write.
//
//	peer server LEAF KEY      listen on 127.0.0.1, print the port, take one
//	                          connection, send back its first line in upper case
//	peer client ADDR NAME CA  connect, verify NAME under CA, read one byte "x"
package main

import (
	"bufio"
	"crypto/tls"
	"crypto/x509"
	"fmt"
	"net"
	"os"
	"strings"
	"time"
)

const limit = 10 * time.Second

func config() *tls.Config {
	return &tls.Config{
		MinVersion:       tls.VersionTLS13,
		CurvePreferences: []tls.CurveID{tls.X25519MLKEM768},
	}
}

func server(leaf, key string) error {
	pair, err := tls.LoadX509KeyPair(leaf, key)
	if err != nil {
		return err
	}
	c := config()
	c.Certificates = []tls.Certificate{pair}
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		return err
	}
	fmt.Println(l.Addr().(*net.TCPAddr).Port)
	conn, err := l.Accept()
	if err != nil {
		return err
	}
	_ = conn.SetDeadline(time.Now().Add(limit))
	t := tls.Server(conn, c)
	defer t.Close()
	line, err := bufio.NewReader(t).ReadString('\n')
	if err != nil {
		return err
	}
	_, err = t.Write([]byte(strings.ToUpper(line)))
	return err
}

func client(addr, name, ca string) error {
	pem, err := os.ReadFile(ca)
	if err != nil {
		return err
	}
	roots := x509.NewCertPool()
	if !roots.AppendCertsFromPEM(pem) {
		return fmt.Errorf("%s: no certificate", ca)
	}
	c := config()
	c.RootCAs = roots
	c.ServerName = name
	conn, err := net.DialTimeout("tcp", addr, limit)
	if err != nil {
		return err
	}
	_ = conn.SetDeadline(time.Now().Add(limit))
	t := tls.Client(conn, c)
	defer t.Close()
	b := make([]byte, 1)
	if _, err := t.Read(b); err != nil {
		return err
	}
	if b[0] != 'x' {
		return fmt.Errorf("the byte of the server is %q", b[0])
	}
	return nil
}

func main() {
	var err error
	switch {
	case len(os.Args) == 4 && os.Args[1] == "server":
		err = server(os.Args[2], os.Args[3])
	case len(os.Args) == 5 && os.Args[1] == "client":
		err = client(os.Args[2], os.Args[3], os.Args[4])
	default:
		err = fmt.Errorf("usage: peer server LEAF KEY | peer client ADDR NAME CA")
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
